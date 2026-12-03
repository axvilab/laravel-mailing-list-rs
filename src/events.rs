//! What the package dispatches. Listen to these to keep another system in step, such as a CRM,
//! or to count sign-ups.

use laravel::event::Event;

/// Someone asked to subscribe and was sent a confirmation email.
#[derive(Clone, Debug, Event)]
pub struct SubscriptionRequested {
    /// The list's key.
    pub list: String,
    /// The address.
    pub email: String,
}

/// Someone confirmed their subscription: from now on they get the list's campaigns.
#[derive(Clone, Debug, Event)]
pub struct Confirmed {
    /// The list's key.
    pub list: String,
    /// The address.
    pub email: String,
}

/// Someone left a list.
#[derive(Clone, Debug, Event)]
pub struct Unsubscribed {
    /// The list's key.
    pub list: String,
    /// The address.
    pub email: String,
}

/// An address was erased from a list with its consent record.
#[derive(Clone, Debug, Event)]
pub struct Forgotten {
    /// The list's key.
    pub list: String,
    /// The address.
    pub email: String,
}

/// Every delivery of a campaign is done.
#[derive(Clone, Debug, Event)]
pub struct CampaignFinished {
    /// The campaign.
    pub campaign_id: i64,
    /// The list's key.
    pub list: String,
    /// How many the mailer accepted.
    pub sent: u64,
    /// How many the mailer refused.
    pub failed: u64,
    /// How many were skipped because the person left or was suppressed.
    pub skipped: u64,
}
