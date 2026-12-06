//! Which of Connect's own MCP servers answers an app, and what it serves.

use connect_core::domain::Grant;
use serde_json::{Value, json};

use super::{
    autodesk, google_drive, google_forms, google_meet, google_tasks, highlevel, models::ToolError,
    ports::VendorApis, slack, youtube,
};

/// The API connectors this server answers for, by app id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connector {
    Drive,
    Tasks,
    Meet,
    Forms,
    Youtube,
    Slack,
    Autodesk,
    HighLevel,
}

impl Connector {
    pub fn of(app_id: &str) -> Option<Self> {
        match app_id {
            "google_drive" => Some(Self::Drive),
            "google_tasks" => Some(Self::Tasks),
            "google_meet" => Some(Self::Meet),
            "google_forms" => Some(Self::Forms),
            "youtube" => Some(Self::Youtube),
            "slack" => Some(Self::Slack),
            "autodesk" => Some(Self::Autodesk),
            "highlevel" => Some(Self::HighLevel),
            _ => None,
        }
    }

    pub fn server_info(self) -> Value {
        let (name, title) = match self {
            Self::Drive => (
                "macro-connect-google-drive",
                "Google Drive, by Macro Connect over Google's Drive and Docs APIs",
            ),
            Self::Tasks => (
                "macro-connect-google-tasks",
                "Google Tasks, by Macro Connect over Google's Tasks API",
            ),
            Self::Meet => (
                "macro-connect-google-meet",
                "Google Meet, by Macro Connect over Google's Meet REST API",
            ),
            Self::Forms => (
                "macro-connect-google-forms",
                "Google Forms, by Macro Connect over Google's Forms API",
            ),
            Self::Youtube => (
                "macro-connect-youtube",
                "YouTube, by Macro Connect over Google's YouTube Data and Analytics APIs",
            ),
            Self::Slack => (
                "macro-connect-slack",
                "Slack, by Macro Connect over Slack's Web API",
            ),
            Self::Autodesk => (
                "macro-connect-autodesk",
                "Autodesk, by Macro Connect over Autodesk Platform Services' Data Management and OSS APIs",
            ),
            Self::HighLevel => (
                "macro-connect-highlevel",
                "HighLevel, by Macro Connect over HighLevel's REST API",
            ),
        };
        json!({"name": name, "title": title, "version": env!("CARGO_PKG_VERSION")})
    }

    pub fn tools(self) -> Vec<Value> {
        match self {
            Self::Drive => google_drive::tools(),
            Self::Tasks => google_tasks::tools(),
            Self::Meet => google_meet::tools(),
            Self::Forms => google_forms::tools(),
            Self::Youtube => youtube::tools(),
            Self::Slack => slack::tools(),
            Self::Autodesk => autodesk::tools(),
            Self::HighLevel => highlevel::tools(),
        }
    }

    pub fn has_tool(self, name: &str) -> bool {
        match self {
            Self::Drive => google_drive::has_tool(name),
            Self::Tasks => google_tasks::has_tool(name),
            Self::Meet => google_meet::has_tool(name),
            Self::Forms => google_forms::has_tool(name),
            Self::Youtube => youtube::has_tool(name),
            Self::Slack => slack::has_tool(name),
            Self::Autodesk => autodesk::has_tool(name),
            Self::HighLevel => highlevel::has_tool(name),
        }
    }

    pub async fn call(
        self,
        apis: &VendorApis,
        grant: &Grant,
        name: &str,
        arguments: &Value,
    ) -> Result<Value, ToolError> {
        let token = grant.access_token.as_str();
        match self {
            Self::Drive => google_drive::call(&*apis.drive, token, name, arguments).await,
            Self::Tasks => google_tasks::call(&*apis.tasks, token, name, arguments).await,
            Self::Meet => google_meet::call(&*apis.meet, token, name, arguments).await,
            Self::Forms => {
                google_forms::call(&*apis.forms, &*apis.forms_drive, token, name, arguments).await
            }
            Self::Youtube => {
                youtube::call(
                    &*apis.youtube,
                    &*apis.youtube_analytics,
                    token,
                    name,
                    arguments,
                )
                .await
            }
            Self::Slack => slack::call(&*apis.slack, token, &grant.scopes, name, arguments).await,
            Self::Autodesk => autodesk::call(&*apis.autodesk, token, name, arguments).await,
            Self::HighLevel => highlevel::call(&*apis.highlevel, token, name, arguments).await,
        }
    }
}

#[cfg(test)]
mod test;
