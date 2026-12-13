#[cfg(windows)]
fn main() {
    winresource::WindowsResource::new()
        .set_icon("../../assets/pith.ico")
        .set("ProductName", "Pith")
        .set("FileDescription", "Local autocomplete for every text box")
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>"#,
        )
        .compile()
        .expect("embed the icon and version info");
}

#[cfg(not(windows))]
fn main() {}
