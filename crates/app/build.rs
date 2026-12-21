#[cfg(windows)]
const MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>"#;

#[cfg(windows)]
fn main() {
    winresource::WindowsResource::new()
        .set_icon("../../assets/pith.ico")
        .set_manifest(MANIFEST)
        .set("ProductName", "Pith")
        .set("FileDescription", "Local autocomplete for every text box")
        .compile()
        .expect("embed the icon, version info and manifest");
}

#[cfg(not(windows))]
fn main() {}
