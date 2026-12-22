# Maildesk

**Private. Local-first. Simple.**

Maildesk is a modern, high-performance desktop mail client designed for speed, security, and absolute privacy. Unlike webmail or other clients, Maildesk is **local-first**: your messages and credentials stay on your device, protected by strong encryption.

| Empty state | Populated inbox (demo mode) | Compose |
|---|---|---|
| ![empty](docs/01_empty.png) | ![inbox](docs/02_inbox.png) | ![compose](docs/03_compose.png) |

## Features

- 🔒 **Zero-Knowledge Security**: All account credentials and settings are stored in an encrypted vault on your disk. Encryption uses **Argon2id** for key derivation and **AES-256-GCM** for data protection.
- ⚡ **High Performance**: Built with Rust and the `egui` framework for a lightning-fast, native experience that respects your CPU and RAM.
- ☁️ **Multiple Providers**: Built-in support for Gmail, Microsoft (Outlook/Office 365), Proton (via Bridge), iCloud, Yahoo, and Fastmail, plus any custom IMAP/SMTP server.
- 🔑 **Simplified Authentication**: Supports both **Sign in with Google/Microsoft (OAuth)** and **App Passwords** with intelligent guidance for providers that block normal passwords.
- ✉️ **Unified Experience**: Unified inbox view across all your accounts.
- 📝 **Full-Featured Composer**: Write messages, manage attachments, and reply/forward with ease.
- 🌓 **Modern UI**: A clean, accessible interface with a focus on typography and readability.

## Security

Maildesk is built on the principle that your mail is yours.
- **No telemetry**: We don't track what you do, who you mail, or when you use the app.
- **Local Vault**: Your master password is never stored and never sent over the network. It is only used to unlock the local vault stored in your system's data directory.
- **Direct Connections**: Maildesk connects directly from your device to your mail provider. No "Maildesk server" sits in between.

## Installation

### Windows
1. Download the latest `Maildesk_Setup.exe` or `maildesk.exe` from the [Releases](https://github.com/nirbhontop/maildesk/releases) page.
2. Run the installer to set up Maildesk in your Program Files.
3. Launch Maildesk and create your private vault.

## Building from Source

You will need the [Rust toolchain](https://rustup.rs/) installed.

```bash
# Clone the repository
git clone https://github.com/nirbhontop/maildesk.git
cd maildesk

# Build and run in release mode
cargo run --release
```

To create the professional installer (requires [Inno Setup](https://jrsoftware.org/isinfo.php)):
```bash
cargo build --release
iscc installer.iss
```

## Configuration

- **Vault Location**: 
  - Windows: `%APPDATA%\Maildesk\vault.json`
  - Overridable via `MAILDESK_DATA_DIR` environment variable.

## Demo mode

Maildesk can run with a built-in sample mailbox so you can explore the interface without connecting a real account:

```powershell
$env:MAILDESK_DEMO = "1"
.\maildesk.exe
```

The demo account (`demo@maildesk.example`) is seeded in-memory only — it never writes to the vault and makes no network calls. All sample messages are clearly labelled as demo data.

## License

MIT
