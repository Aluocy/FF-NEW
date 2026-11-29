use crate::{Result, workbook};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_TEMPLATE: &str = "系统内置 · 开发邮件模版.docx";
pub fn builtin_text() -> Result<String> {
    workbook::doc_text(include_bytes!("../../resources/template.docx"))
}
#[derive(Clone, Serialize)]
pub struct Template {
    pub name: String,
    pub text: String,
}
impl Template {
    pub fn read(path: Option<&Path>) -> Result<Self> {
        let (name, text) = match path {
            Some(path) => {
                if !path
                    .extension()
                    .and_then(|v| v.to_str())
                    .is_some_and(|v| v.eq_ignore_ascii_case("docx"))
                {
                    return Err("请选择 .docx 模板。".into());
                }
                (
                    path.file_name()
                        .ok_or("模板文件名无效")?
                        .to_string_lossy()
                        .into_owned(),
                    workbook::template(path)?,
                )
            }
            None => (DEFAULT_TEMPLATE.into(), builtin_text()?),
        };
        if text.trim().is_empty() || text.chars().count() > 60000 {
            return Err("模板正文为空或超过 60,000 字符。".into());
        }
        Ok(Self { name, text })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Rules {
    pub intro_required: bool,
    pub sender: String,
    pub company: String,
    pub offices: String,
    pub intro_details: String,
    pub routes_required: bool,
    pub routes_guidance: String,
    pub clients_required: bool,
    pub clients: String,
    pub website_required: bool,
    pub website: String,
    pub inquiry_required: bool,
    pub inquiry_fields: String,
    pub inquiry_guidance: String,
    pub signature: String,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            intro_required: true,
            sender: "Zeya".into(),
            company: "CHIMON International Logistics".into(),
            offices: "Beijing, Tianjin, Shanghai, Shenzhen".into(),
            intro_details: "按模板需要提及创立于 2011 年。".into(),
            routes_required: true,
            routes_guidance: String::new(),
            clients_required: true,
            clients: "SINOPEC, TEBA, CRRC".into(),
            website_required: true,
            website: "www.chimon.com.cn".into(),
            inquiry_required: true,
            inquiry_fields: "origin, destination, commodity, weight, dimensions".into(),
            inquiry_guidance: "邀请对方发来一票货物信息，便于比较航线和报价。".into(),
            signature: String::new(),
        }
    }
}
impl Rules {
    pub fn checked(mut self) -> Result<Self> {
        for (value, max) in [
            (&mut self.sender, 100),
            (&mut self.company, 180),
            (&mut self.offices, 500),
            (&mut self.intro_details, 700),
            (&mut self.routes_guidance, 700),
            (&mut self.clients, 500),
            (&mut self.website, 220),
            (&mut self.inquiry_fields, 500),
            (&mut self.inquiry_guidance, 700),
            (&mut self.signature, 400),
        ] {
            *value = value.trim().to_owned();
            if value.chars().count() > max
                || value
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            {
                return Err("写信规则字段过长或含有不可用字符。".into());
            }
        }
        if self.intro_required && (self.sender.is_empty() || self.company.is_empty())
            || self.clients_required && fields(&self.clients).next().is_none()
            || self.inquiry_required && fields(&self.inquiry_fields).next().is_none()
        {
            return Err("请填写已勾选为必写的发件人、公司名、合作客户或询价字段。".into());
        }
        if self.website_required && website_key(&self.website).is_none() {
            return Err("请输入可用的官网，例如 www.chimon.com.cn。".into());
        }
        Ok(self)
    }
}
pub fn fields(value: &str) -> impl Iterator<Item = &str> {
    value
        .split([',', '，', '、', ';', '；', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
}
pub fn website_key(value: &str) -> Option<String> {
    let value = value.trim();
    let url = reqwest::Url::parse(
        if value.contains("://") {
            value.to_owned()
        } else {
            format!("https://{value}")
        }
        .as_str(),
    )
    .ok()?;
    let host = url.host_str()?;
    if !matches!(url.scheme(), "http" | "https")
        || !host.contains('.')
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let host = host.strip_prefix("www.").unwrap_or(host);
    Some(format!("{host}{}", url.path().trim_end_matches('/')).to_ascii_lowercase())
}
