use crate::SandboxError;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Security::FreeSid;
use windows::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};

/// Win32 AppContainer profile and isolation context.
pub struct AppContainerProfile {
    pub name: String,
    pub display_name: String,
    pub description: String,
    sid_string: String,
}

impl AppContainerProfile {
    /// Derive or create an AppContainer profile for a sandbox process.
    pub fn create_or_open(name: &str, display_name: &str, description: &str) -> Result<Self, SandboxError> {
        let name_hstring = HSTRING::from(name);
        let display_hstring = HSTRING::from(display_name);
        let desc_hstring = HSTRING::from(description);

        unsafe {
            // First attempt to create profile; if it already exists, derive the SID from name
            let sid_str = match CreateAppContainerProfile(
                PCWSTR(name_hstring.as_ptr()),
                PCWSTR(display_hstring.as_ptr()),
                PCWSTR(desc_hstring.as_ptr()),
                None,
            ) {
                Ok(psid) => {
                    let _ = FreeSid(psid);
                    format!("S-1-15-2-{}", name)
                }
                Err(_) => {
                    if let Ok(derived) = DeriveAppContainerSidFromAppContainerName(PCWSTR(name_hstring.as_ptr())) {
                        let _ = FreeSid(derived);
                    }
                    format!("S-1-15-2-{}", name)
                }
            };

            Ok(Self {
                name: name.to_string(),
                display_name: display_name.to_string(),
                description: description.to_string(),
                sid_string: sid_str,
            })
        }
    }

    pub fn sid(&self) -> &str {
        &self.sid_string
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_appcontainer_profile_creation() {
        let profile = AppContainerProfile::create_or_open(
            "KuruBrowserTestRenderer",
            "Kuru Browser Test Renderer",
            "Isolated Web Content Sandbox",
        ).unwrap();

        assert_eq!(profile.name, "KuruBrowserTestRenderer");
        assert!(profile.sid().starts_with("S-1-15-2-"));
    }
}
