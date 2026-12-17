fn main() {
    println!("cargo:rerun-if-changed=../mindrop-iced/assets/mindrop.ico");
    println!("cargo:rerun-if-changed=../mindrop-iced/assets/mindrop.png");

    #[cfg(windows)]
    {
        let ver = env!("CARGO_PKG_VERSION");
        let mut res = winresource::WindowsResource::new();
        let icon_path = "../mindrop-iced/assets/mindrop.ico";
        if std::path::Path::new(icon_path).exists() {
            res.set_icon(icon_path);
        }
        res.set("ProductName", "MinDrop MinSetup");
        res.set(
            "FileDescription",
            "MinDrop MinSetup — Split-Hero Pure Rust Native Installer",
        );
        res.set("CompanyName", "MinStudio · Quốc Minh");
        res.set("FileVersion", &format!("{ver}.0"));
        res.set("ProductVersion", ver);
        res.set_manifest(&format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="{ver}.0" processorArchitecture="amd64" name="MinStudio.MinDrop.Setup" type="win32"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#
        ));
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource compile skipped: {e}");
        }
    }
}
