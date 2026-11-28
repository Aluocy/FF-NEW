use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Channel {
    Production,
    Test,
}

static CHANNEL: OnceLock<Channel> = OnceLock::new();

impl Channel {
    pub fn initialize(identifier: &str) {
        let channel = match identifier {
            "com.chimon.outreach" => Self::Production,
            "com.chimon.outreach.test" => Self::Test,
            _ => panic!("Unsupported application identifier: {identifier}"),
        };
        CHANNEL.set(channel).expect("channel initialized once");
    }

    pub fn current() -> Self {
        #[cfg(test)]
        return CHANNEL.get().copied().unwrap_or(Self::Production);
        #[cfg(not(test))]
        *CHANNEL
            .get()
            .expect("channel initialized before opening local resources")
    }

    pub fn data_folder(self) -> &'static str {
        match self {
            Self::Production => "ChimonOutreach",
            Self::Test => "ChimonOutreachTest",
        }
    }

    pub fn credential_service(self) -> &'static str {
        match self {
            Self::Production => "Chimon Outreach",
            Self::Test => "Chimon Outreach Test",
        }
    }

    pub fn native_host(self) -> &'static str {
        match self {
            Self::Production => "com.chimon.outreach",
            Self::Test => "com.chimon.outreach.test",
        }
    }

    pub fn extension_identity(self) -> &'static str {
        match self {
            Self::Production => include_str!("../../extension/identity.json"),
            Self::Test => include_str!("../../extension/identity.test.json"),
        }
    }
}
