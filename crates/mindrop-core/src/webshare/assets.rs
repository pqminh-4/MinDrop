use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../web-portal/dist"]
pub struct PortalAssets;
