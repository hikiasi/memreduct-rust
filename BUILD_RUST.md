# Build Mem Reduct Rust

Use Windows x64, stable Rust MSVC, Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. Run PowerShell from the repository root.

~~~powershell
rustup default stable-x86_64-pc-windows-msvc
rustup component add clippy rustfmt
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release
.\target\release\memreduct.exe -portable
~~~

## Distribution

Install 7-Zip and Inno Setup 6 with Russian language support. Run ./scripts/package.ps1 in PowerShell 7 or dispatch Build Windows release on GitHub Actions. The distribution profile generates the EXE and its matching PDB together. The script creates portable and symbol archives and a per-user installer in dist.

Verify the installer before signing it locally with the publisher key. Generate SHA-256 checksums after signing. Publish the assets against the tested commit using a tag such as v.3.5.3. Keep the private key outside the repository. The application opens the fork release page for manual updates.
