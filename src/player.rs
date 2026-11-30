pub type PlayerError = libmpv2::Error;

pub struct Player {
    mpv: libmpv2::Mpv,
}

impl Player {
    pub fn new() -> Result<Self, PlayerError> {
        let mpv = libmpv2::Mpv::with_initializer(|init| {
            init.set_option("config", "no")?;
            init.set_option("vo", "libmpv")?;
            init.set_option("osc", "no")?;
            init.set_option("input-default-bindings", "no")?;
            init.set_option("force-window", "no")?;
            Ok(())
        })?;
        Ok(Self { mpv })
    }

    pub fn handle(&self) -> &libmpv2::Mpv {
        &self.mpv
    }

    pub fn version(&self) -> String {
        self.mpv.get_property("mpv-version").unwrap_or_default()
    }

    pub fn get_option(&self, name: &str) -> Option<String> {
        self.mpv
            .get_property(&format!("options/{name}"))
            .ok()
    }
}
