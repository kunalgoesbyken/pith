use ureq::tls::TlsConfig;

#[cfg(windows)]
pub(crate) fn tls() -> TlsConfig {
    use ureq::tls::RootCerts;
    TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .build()
}

#[cfg(not(windows))]
pub(crate) fn tls() -> TlsConfig {
    TlsConfig::default()
}
