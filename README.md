# WiFiQRGen

### Generate scannable Wi-Fi QR codes directly in your terminal!

WiFiQRGen is a fast, lightweight Rust CLI utility for Linux that reads your saved NetworkManager Wi-Fi profiles, retrieves their credentials, and renders a crisp, scannable QR code right in your terminal. No more typing long passwords on your phone—just scan and connect!

---

## 🔥 Features

- **Interactive & Direct Modes** — Pick a saved network interactively, target one by name/SSID, or generate a QR code for your currently active Wi-Fi (`--active`).
- **Complete Security Support** — Works with WPA/WPA2/WPA3-Personal, WEP, Open (passwordless), and Hidden (`H:true`) networks.
- **Standards-Compliant QR Payloads** — Properly escapes special characters (`\`, `;`, `,`, `"`, `:`) per the ZXing Wi-Fi QR specification so phone cameras scan reliably.
- **Zero Extra Dependencies** — Built purely on Rust's standard library and the `qrcode` crate.
- **Script-Friendly** — Automatically disables ANSI escape codes when output is piped or `NO_COLOR` is set.

---

## 🚀 Installation

### Prerequisites

- **Rust toolchain** (`cargo` & `rustc`) → [Install Rust](https://www.rust-lang.org/tools/install)
- **NetworkManager** (`nmcli`) running on Linux

### Build from Source

```bash
git clone https://github.com/by3lish/wifiqrgen.git
cd wifiqrgen
cargo build --release
```

Run the compiled binary:

```bash
./target/release/wifiqrgen
```

Or install it into `~/.cargo/bin`:

```bash
cargo install --path .
```

---

## 📝 Usage

### Interactive Mode

Run `wifiqrgen` with no arguments to pick from your saved Wi-Fi networks:

```bash
wifiqrgen
```

Example output:

```text
Available Saved Wi-Fi Networks:

  1. HomeWiFi [active]
  2. OfficeNetwork
  3. CoffeeShop_Free

Enter network number (1-3) or `q` to quit: 1
```

Scan the displayed terminal QR code with your phone's camera to connect immediately.

### CLI Flags & Options

```text
USAGE:
  wifiqrgen [OPTIONS] [SSID | CONNECTION_NAME]

MODES:
  (no args)              Interactively pick a saved Wi-Fi network
  <SSID>                 Generate QR code directly for a saved Wi-Fi network
  -a, --active           Generate QR code for the currently active Wi-Fi
  -l, --list             List all saved Wi-Fi connection profiles

OPTIONS:
  -p, --show-password    Display network credentials in plain text below QR
      --no-color         Disable colored terminal output
  -h, --help             Print this help message
  -v, --version          Print version information
```

### Examples

- **Generate QR code for your currently connected Wi-Fi:**
  ```bash
  wifiqrgen --active
  ```

- **Generate QR code for a specific network and show the password below it:**
  ```bash
  wifiqrgen "HomeWiFi" --show-password
  ```

- **List saved Wi-Fi networks (pipe-friendly for tools like `fzf`):**
  ```bash
  wifiqrgen --list
  ```

---

## 🛠️ Troubleshooting

**1. `nmcli` was not found or no networks are listed?**
- Verify NetworkManager is installed and active:
  ```bash
  systemctl status NetworkManager
  nmcli connection show
  ```

**2. Permission denied / password cannot be retrieved?**
- Depending on your distro's Polkit rules, reading saved Wi-Fi PSKs may require root privileges:
  ```bash
  sudo wifiqrgen
  ```

**3. Enterprise (802.1X / EAP) networks?**
- Standard `WIFI:` QR codes only support WPA/WPA2/WPA3-Personal, WEP, and Open networks, so 802.1X enterprise profiles are intentionally flagged with a clear message.

---

## 🤝 Contributing

Contributions and bug reports are welcome!

1. Fork the repository
2. Create a feature branch: `git checkout -b feature/my-feature`
3. Commit your changes: `git commit -m "Add my feature"`
4. Push to your branch: `git push origin feature/my-feature`
5. Open a Pull Request

---

## 📄 License

Licensed under the [MIT License](LICENSE).

---

## ✨ Author

**Elish** — [GitHub](https://github.com/by3lish) · [byelish6@gmail.com](mailto:byelish6@gmail.com)
