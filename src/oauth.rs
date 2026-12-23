use crate::model::OAuthProvider;
use crate::vault::OAuthClient;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::Utc;
use rand::RngCore;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_SCOPE: &str = "openid email profile https://mail.google.com/";

const MICROSOFT_AUTH_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const MICROSOFT_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const MICROSOFT_SCOPE: &str = "offline_access openid email profile https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send";

const CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Debug)]
pub struct OAuthIdentity {
    pub email: String,
    pub name: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}

#[derive(Clone, Debug)]
pub struct TokenRefresh {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: i64,
}

fn token_url(provider: OAuthProvider) -> &'static str {
    match provider {
        OAuthProvider::Google => GOOGLE_TOKEN_URL,
        OAuthProvider::Microsoft => MICROSOFT_TOKEN_URL,
    }
}

fn scopes(provider: OAuthProvider) -> &'static str {
    match provider {
        OAuthProvider::Google => GOOGLE_SCOPE,
        OAuthProvider::Microsoft => MICROSOFT_SCOPE,
    }
}

fn pkce_pair() -> (String, String) {
    let mut bytes = [0u8; 48];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    (verifier, challenge)
}

fn random_token(bytes_len: usize) -> String {
    let mut bytes = vec![0u8; bytes_len];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn build_auth_url(
    provider: OAuthProvider,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    code_challenge: &str,
    login_hint: &str,
) -> String {
    let base = match provider {
        OAuthProvider::Google => GOOGLE_AUTH_URL,
        OAuthProvider::Microsoft => MICROSOFT_AUTH_URL,
    };
    let mut url = url::Url::parse(base).expect("static OAuth URL is valid");
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("scope", scopes(provider))
            .append_pair("state", state)
            .append_pair("code_challenge", code_challenge)
            .append_pair("code_challenge_method", "S256");
        match provider {
            OAuthProvider::Google => {
                pairs
                    .append_pair("access_type", "offline")
                    .append_pair("prompt", "consent")
                    .append_pair("include_granted_scopes", "true");
            }
            OAuthProvider::Microsoft => {
                pairs
                    .append_pair("response_mode", "query")
                    .append_pair("prompt", "select_account");
            }
        }
        if !login_hint.trim().is_empty() {
            pairs.append_pair("login_hint", login_hint.trim());
        }
    }
    url.to_string()
}

pub fn parse_identity_from_id_token(id_token: &str) -> Option<(String, String)> {
    let payload = id_token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| STANDARD_NO_PAD.decode(payload))
        .ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let email = value
        .get("email")
        .and_then(Value::as_str)
        .or_else(|| value.get("preferred_username").and_then(Value::as_str))
        .or_else(|| value.get("upn").and_then(Value::as_str))?
        .trim()
        .to_string();
    if email.is_empty() {
        return None;
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    Some((email, name))
}

fn parse_target(target: &str) -> HashMap<String, String> {
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}

fn oauth_error_from_value(value: &Value) -> String {
    let description = value
        .get("error_description")
        .and_then(Value::as_str)
        .or_else(|| value.get("error").and_then(Value::as_str))
        .unwrap_or("The provider did not give a reason.");
    clean_error_text(description)
}

fn clean_error_text(input: &str) -> String {
    let single_line = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.chars().count() > 300 {
        let mut cut: String = single_line.chars().take(300).collect();
        cut.push('…');
        cut
    } else {
        single_line
    }
}

fn post_token_request(
    provider: OAuthProvider,
    params: &[(&str, String)],
) -> Result<Value, String> {
    let agent = ureq::builder()
        .timeout_connect(Duration::from_secs(20))
        .timeout(Duration::from_secs(40))
        .build();
    let pairs: Vec<(&str, &str)> = params
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    let response = agent.post(token_url(provider)).send_form(&pairs);
    let text = match response {
        Ok(resp) => resp
            .into_string()
            .map_err(|e| format!("Could not read the sign-in response: {e}"))?,
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            let message = serde_json::from_str::<Value>(&body)
                .map(|v| oauth_error_from_value(&v))
                .unwrap_or_else(|_| clean_error_text(&body));
            return Err(format!("Sign-in failed ({code}): {message}"));
        }
        Err(e) => return Err(format!("Could not reach the sign-in server: {e}")),
    };
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| "The sign-in server sent an unreadable response.".to_string())?;
    if value.get("error").is_some() {
        return Err(format!("Sign-in failed: {}", oauth_error_from_value(&value)));
    }
    Ok(value)
}

fn expires_at_from(value: &Value) -> i64 {
    let expires_in = value
        .get("expires_in")
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        .unwrap_or(3600)
        .max(60);
    Utc::now().timestamp() + expires_in
}

fn exchange_code(
    provider: OAuthProvider,
    client: &OAuthClient,
    code: &str,
    code_verifier: &str,
    redirect_uri: &str,
) -> Result<Value, String> {
    let mut params: Vec<(&str, String)> = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.to_string()),
        ("client_id", client.client_id.trim().to_string()),
        ("redirect_uri", redirect_uri.to_string()),
        ("code_verifier", code_verifier.to_string()),
    ];
    if provider == OAuthProvider::Google {
        params.push(("client_secret", client.client_secret.trim().to_string()));
    }
    post_token_request(provider, &params)
}

pub fn refresh_access_token(
    provider: OAuthProvider,
    client: &OAuthClient,
    refresh_token: &str,
) -> Result<TokenRefresh, String> {
    let mut params: Vec<(&str, String)> = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", refresh_token.to_string()),
        ("client_id", client.client_id.trim().to_string()),
    ];
    match provider {
        OAuthProvider::Google => {
            params.push(("client_secret", client.client_secret.trim().to_string()));
        }
        OAuthProvider::Microsoft => {
            params.push(("scope", MICROSOFT_SCOPE.to_string()));
        }
    }
    let value = post_token_request(provider, &params)?;
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| "The sign-in server did not return an access token.".to_string())?
        .to_string();
    let refresh_token = value
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    Ok(TokenRefresh {
        access_token,
        refresh_token,
        expires_at: expires_at_from(&value),
    })
}

fn html_page(title: &str, message: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font-family:system-ui,sans-serif;background:#f3f5f1;color:#1b2420;\
         display:flex;align-items:center;justify-content:center;height:100vh;margin:0}}\
         main{{background:#fff;border:1px solid #e3e7e2;border-radius:18px;padding:34px 40px;\
         max-width:480px;box-shadow:0 14px 40px #14201c1a}}h1{{font-size:22px;margin:0 0 10px}}\
         p{{margin:0;color:#5d6b64;line-height:1.5}}</style></head><body><main>\
         <h1>{title}</h1><p>{message}</p></main></body></html>"
    )
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn read_request_target(stream: &mut TcpStream) -> Option<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
    let mut buffer = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                if buffer.windows(4).any(|w| w == b"\r\n\r\n") || buffer.len() > 16_384 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&buffer);
    let first_line = text.lines().next()?;
    let mut parts = first_line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    if method != "GET" {
        return None;
    }
    Some(target.to_string())
}

/// Run the full loopback OAuth flow. This opens the system browser directly on
/// the provider's page. No intermediate server is involved.
pub fn authorize(
    provider: OAuthProvider,
    client: &OAuthClient,
    login_hint: &str,
) -> Result<OAuthIdentity, String> {
    if client.client_id.trim().is_empty() {
        return Err("Enter an OAuth client ID first.".to_string());
    }
    if provider == OAuthProvider::Google && client.client_secret.trim().is_empty() {
        return Err("Enter the OAuth client secret for your Google desktop app.".to_string());
    }

    let bind_host = match provider {
        OAuthProvider::Google => "127.0.0.1",
        OAuthProvider::Microsoft => "localhost",
    };
    let listener = TcpListener::bind((bind_host, 0))
        .map_err(|e| format!("Could not start the local sign-in listener: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Could not start the local sign-in listener: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Could not start the local sign-in listener: {e}"))?
        .port();
    let redirect_uri = match provider {
        OAuthProvider::Google => format!("http://127.0.0.1:{port}"),
        OAuthProvider::Microsoft => format!("http://localhost:{port}"),
    };

    let (code_verifier, code_challenge) = pkce_pair();
    let state = random_token(24);
    let auth_url = build_auth_url(
        provider,
        client.client_id.trim(),
        &redirect_uri,
        &state,
        &code_challenge,
        login_hint,
    );
    webbrowser::open(&auth_url).map_err(|e| {
        format!("Could not open your web browser for sign-in: {e}. Make sure a default browser is set.")
    })?;

    let deadline = Instant::now() + CALLBACK_TIMEOUT;
    let mut auth_code: Option<String> = None;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let Some(target) = read_request_target(&mut stream) else {
                    respond(
                        &mut stream,
                        "400 Bad Request",
                        &html_page("Sign-in could not continue", "Close this tab and try again from Maildesk."),
                    );
                    continue;
                };
                let path = target.split('?').next().unwrap_or("/");
                if path == "/favicon.ico" {
                    respond(&mut stream, "204 No Content", "");
                    continue;
                }
                let params = parse_target(&target);
                if let Some(error) = params.get("error") {
                    let description = params
                        .get("error_description")
                        .cloned()
                        .unwrap_or_else(|| error.clone());
                    respond(
                        &mut stream,
                        "400 Bad Request",
                        &html_page(
                            "Sign-in was not completed",
                            "You can close this tab and return to Maildesk to try again.",
                        ),
                    );
                    return Err(format!("Sign-in was cancelled or refused: {}", clean_error_text(&description)));
                }
                if let Some(code) = params.get("code") {
                    let returned_state = params.get("state").cloned().unwrap_or_default();
                    if returned_state != state {
                        respond(
                            &mut stream,
                            "400 Bad Request",
                            &html_page("Sign-in check failed", "Close this tab and try again from Maildesk."),
                        );
                        return Err("The sign-in response did not match this request. Try again.".to_string());
                    }
                    respond(
                        &mut stream,
                        "200 OK",
                        &html_page(
                            "You are signed in",
                            "You can close this tab and return to Maildesk.",
                        ),
                    );
                    auth_code = Some(code.clone());
                    break;
                }
                respond(
                    &mut stream,
                    "404 Not Found",
                    &html_page("Nothing here", "Return to Maildesk and finish signing in there."),
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(40));
            }
            Err(e) => return Err(format!("The local sign-in listener stopped: {e}")),
        }
    }

    let code = auth_code.ok_or_else(|| {
        "Sign-in timed out after 5 minutes. Start it again when you are ready.".to_string()
    })?;
    let token_value = exchange_code(provider, client, &code, &code_verifier, &redirect_uri)?;
    let access_token = token_value
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| "The provider did not return an access token.".to_string())?
        .to_string();
    let refresh_token = token_value
        .get("refresh_token")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            "The provider did not return a refresh token. Remove Maildesk from your account's connected apps and sign in again.".to_string()
        })?
        .to_string();
    let id_token = token_value.get("id_token").and_then(Value::as_str);
    let (email, name) = id_token
        .and_then(parse_identity_from_id_token)
        .or_else(|| {
            let hint = login_hint.trim();
            if hint.contains('@') {
                Some((hint.to_string(), String::new()))
            } else {
                None
            }
        })
        .ok_or_else(|| "Signed in, but the account email could not be read from the response.".to_string())?;

    Ok(OAuthIdentity {
        email,
        name,
        access_token,
        refresh_token,
        expires_at: expires_at_from(&token_value),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> OAuthClient {
        OAuthClient {
            client_id: "client-id-123".to_string(),
            client_secret: "client-secret-456".to_string(),
        }
    }

    #[test]
    fn auth_url_has_pkce_and_provider_scopes() {
        let url = build_auth_url(
            OAuthProvider::Google,
            "cid",
            "http://127.0.0.1:5555",
            "state-1",
            "challenge-1",
            "me@gmail.com",
        );
        let parsed = url::Url::parse(&url).unwrap();
        let params: HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(params.get("client_id").map(String::as_str), Some("cid"));
        assert_eq!(params.get("code_challenge_method").map(String::as_str), Some("S256"));
        assert_eq!(params.get("code_challenge").map(String::as_str), Some("challenge-1"));
        assert_eq!(params.get("access_type").map(String::as_str), Some("offline"));
        assert_eq!(params.get("prompt").map(String::as_str), Some("consent"));
        assert!(params.get("scope").unwrap().contains("https://mail.google.com/"));
        assert_eq!(params.get("redirect_uri").map(String::as_str), Some("http://127.0.0.1:5555"));
        assert_eq!(params.get("login_hint").map(String::as_str), Some("me@gmail.com"));

        let ms = build_auth_url(
            OAuthProvider::Microsoft,
            "cid-ms",
            "http://localhost:5555",
            "state-2",
            "challenge-2",
            "",
        );
        let parsed = url::Url::parse(&ms).unwrap();
        let params: HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert!(params.get("scope").unwrap().contains("IMAP.AccessAsUser.All"));
        assert!(params.get("scope").unwrap().contains("SMTP.Send"));
        assert!(params.get("scope").unwrap().contains("offline_access"));
        assert!(!params.contains_key("login_hint"));
    }

    #[test]
    fn pkce_challenge_is_derived_from_verifier() {
        let (verifier, challenge) = pkce_pair();
        assert!(verifier.len() >= 43);
        let digest = Sha256::digest(verifier.as_bytes());
        assert_eq!(challenge, URL_SAFE_NO_PAD.encode(digest));
    }

    #[test]
    fn reads_identity_from_id_token_payload() {
        let payload = URL_SAFE_NO_PAD.encode(
            br#"{"email":"ada@example.com","name":"Ada Lovelace","aud":"x"}"#,
        );
        let token = format!("header.{payload}.signature");
        let (email, name) = parse_identity_from_id_token(&token).unwrap();
        assert_eq!(email, "ada@example.com");
        assert_eq!(name, "Ada Lovelace");
        assert!(parse_identity_from_id_token("not-a-token").is_none());
    }

    #[test]
    fn parses_callback_query() {
        let params = parse_target("/?code=abc%20123&state=xyz&scope=a+b");
        assert_eq!(params.get("code").map(String::as_str), Some("abc 123"));
        assert_eq!(params.get("state").map(String::as_str), Some("xyz"));
        assert_eq!(params.get("scope").map(String::as_str), Some("a b"));
    }

    #[test]
    fn formats_oauth_errors_cleanly() {
        let value: Value = serde_json::from_str(
            r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked.\nDetails here."}"#,
        )
        .unwrap();
        assert_eq!(oauth_error_from_value(&value), "Token has been expired or revoked. Details here.");
        let missing: Value = serde_json::from_str(r#"{"error":"access_denied"}"#).unwrap();
        assert_eq!(oauth_error_from_value(&missing), "access_denied");
        assert_eq!(client().client_id, "client-id-123");
    }
}
