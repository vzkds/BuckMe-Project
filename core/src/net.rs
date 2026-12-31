//! The two questions the app asks the internet: quotes and new version. It never sends user data.

use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// The text of a page, or nothing if it fails.
pub(crate) fn read(url: &str) -> Option<String> {
    let tls = TlsConfig::builder();
    #[cfg(feature = "tls-system")]
    let tls = tls.provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier);
    #[cfg(not(feature = "tls-system"))]
    let tls = tls.provider(TlsProvider::Rustls).root_certs(RootCerts::WebPki);
    let web: ureq::Agent =
        ureq::Agent::config_builder().tls_config(tls.build()).user_agent("BuckMe").timeout_global(Some(Duration::from_secs(10))).build().into();
    web.get(url).call().ok()?.body_mut().read_to_string().ok()
}
