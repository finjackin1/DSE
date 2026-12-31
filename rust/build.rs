fn main() {
    println!("cargo:rerun-if-changed=dados");
    println!("cargo:rerun-if-changed=dse.manifest");
    winresource::WindowsResource::new()
        .set_icon_with_id("dados/dse_icon.ico", "1")
        .set_manifest_file("dse.manifest")
        .set("ProductName", "DSE")
        .set("FileDescription", "DSE")
        .set("CompanyName", "finjackin")
        .set("LegalCopyright", "Copyright (C) 2026 finjackin")
        .compile()
        .unwrap();
    // Só entram na memória quando usadas: desenho (janela aberta), internet
    // (procurar atualização), Bluetooth (desligar o controle).
    println!("cargo:rustc-link-lib=delayimp");
    for dll in ["gdiplus", "winhttp", "bcrypt", "dwmapi", "ole32", "bluetoothapis", "shlwapi", "shell32", "advapi32", "hid", "cfgmgr32"] {
        let nome = format!("{dll}.dll");
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{nome}");
    }
    println!("cargo:rustc-link-arg-bins=/DELAY:UNLOAD");
    println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
}
