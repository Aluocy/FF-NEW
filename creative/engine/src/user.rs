use super::*;

#[derive(Debug, Clone)]
pub struct UserContext {
    pub user_id: String,
    pub display_name: Option<String>,
    pub role: Option<String>,
}

impl UserContext {
    pub fn new(user_id: impl Into<String>) -> Self {
        Self {
            user_id: user_id.into(),
            display_name: None,
            role: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UserProfile {
    pub user_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub mobile: Option<String>,
    pub email: Option<String>,
    pub status: String,
    pub role: String,
    pub updated_at: Option<String>,
}

impl UserProfile {
    pub fn context(&self) -> UserContext {
        UserContext {
            user_id: self.user_id.clone(),
            display_name: Some(self.display_name.clone()),
            role: Some(self.role.clone()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExternalIdentity {
    pub provider: String,
    pub corp_id: Option<String>,
    pub provider_user_id: String,
    pub provider_union_id: Option<String>,
    pub provider_open_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UserProvisionRequest {
    pub user_id: Option<String>,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub mobile: Option<String>,
    pub email: Option<String>,
    pub role: Option<String>,
}

impl UserProvisionRequest {
    pub fn dev_user(user_id: impl Into<String>) -> Self {
        let user_id = user_id.into();
        Self {
            user_id: Some(user_id.clone()),
            display_name: Some(user_id),
            avatar_url: None,
            mobile: None,
            email: None,
            role: Some("user".to_string()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExternalUserProfile {
    pub identity: ExternalIdentity,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub mobile: Option<String>,
    pub email: Option<String>,
    pub raw_profile: json::Value,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedUser {
    pub user: UserProfile,
}

#[derive(Debug, Clone)]
pub struct UserSession {
    pub token: String,
    pub user: UserProfile,
}

#[cfg(feature = "cloud")]
#[engine]
pub trait Supply {
    async fn load_user(&self, context: &Context, user_id: String) -> Result<Option<UserProfile>>;

    async fn provision_user(
        &self,
        context: &Context,
        request: UserProvisionRequest,
    ) -> Result<UserProfile>;

    async fn login_external_user(
        &self,
        context: &Context,
        profile: ExternalUserProfile,
    ) -> Result<AuthenticatedUser>;
}

#[cfg(feature = "cloud")]
impl Engine {
    pub async fn load_user(
        &self,
        context: &Context,
        user_id: impl Into<String>,
    ) -> Result<Option<UserProfile>> {
        self.supply.load_user(context, user_id.into()).await
    }

    pub async fn provision_user(
        &self,
        context: &Context,
        request: UserProvisionRequest,
    ) -> Result<UserProfile> {
        self.supply.provision_user(context, request).await
    }

    pub async fn login_external_user(
        &self,
        context: &Context,
        profile: ExternalUserProfile,
    ) -> Result<AuthenticatedUser> {
        self.supply.login_external_user(context, profile).await
    }
}
