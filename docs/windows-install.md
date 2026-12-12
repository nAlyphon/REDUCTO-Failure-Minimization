# Install REDUCTO on Windows

Download `REDUCTO-Setup-v0.2.0-windows-x64.exe` from the [release page](https://github.com/nAlyphon/REDUCTO-Failure-Minimization/releases/tag/v0.2.0). The installer is a native Windows wizard and installs the Rust command-line executable and MIT license.

1. Open setup and review the license.
2. Choose an installation directory. The default is a per-user location under Local AppData.
3. Keep the optional PATH task selected to make the `reducto` command available in a new terminal.
4. Finish setup. Open a new PowerShell or Command Prompt window and run:

```powershell
reducto --version
reducto --help
```

If PATH integration is disabled, invoke `reducto.exe` directly from the selected installation directory. The application operates entirely through its existing CLI.

## Uninstallation

Open Windows Settings, Apps, Installed apps, select REDUCTO, then choose Uninstall. The uninstaller removes the installed CLI and license. It removes a PATH entry created by setup while preserving unrelated entries. Existing input files, minimized outputs, and reports outside the installation directory are unaffected.

The executable and installer are unsigned. Compare the setup file with the accompanying SHA-256 checksum before use. A checksum verifies content relative to the supplied digest.

## Build the installer

Install the stable Rust toolchain and a compatible Inno Setup compiler (the tested version is 6.7.3). The project uses Inno Setup solely as the packaging tool; check its own licensing conditions when using the compiler commercially.

```powershell
.\packaging\build-windows.ps1 -Compiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'
```

The setup and SHA-256 checksum are generated under `target/installer/`. The smoke test installs to an isolated generated directory, checks the CLI, and runs the uninstaller. Run with `-CheckPath` on a disposable Windows runner to exercise user PATH integration.
