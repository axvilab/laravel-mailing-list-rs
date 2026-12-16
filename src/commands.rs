//! The package's console commands.

use std::fs::File;
use std::path::PathBuf;

use laravel::console::{Console, command};
use laravel::model::create;
use laravel::prelude::*;

use crate::config::config;
use crate::email::Email;
use crate::lists;
use crate::models::{Campaign, Status, Subscriber, Suppression, SuppressionReason};
use crate::transfer::{ImportMode, export_csv, import_csv};

/// Import subscribers from a CSV file with an `email` column, and optionally `name` and `locale`.
#[command("mailing-list:import", isolatable)]
pub async fn import(
    /// The list's key.
    list: String,
    /// The CSV file.
    file: PathBuf,
    /// You hold their consent already: subscribe them at once, without an email.
    #[arg(long, conflicts_with = "send_confirmation")]
    subscribed: bool,
    /// Send each new person the confirmation email; they join once they confirm.
    #[arg(long)]
    send_confirmation: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let mode = match (subscribed, send_confirmation) {
        (true, _) => ImportMode::Subscribed,
        (_, true) => ImportMode::SendConfirmation,
        _ => {
            console.error(
                "Say how to treat the people you import: --subscribed if you hold their consent, \
                 or --send-confirmation to ask them.",
            );
            return Ok(1);
        }
    };
    let list = lists::get(&list).await?;
    let input = File::open(&file).map_err(|e| laravel::Error::msg(format!("{}: {e}", file.display())))?;
    let report = import_csv(&list, input, mode).await?;
    for (line, value) in &report.invalid {
        console.warn(format!("Line {line}: `{value}` isn't an email address."));
    }
    console.success(format!(
        "Added {}, already subscribed {}, suppressed {}, invalid {}.",
        report.added,
        report.unchanged,
        report.suppressed,
        report.invalid.len()
    ));
    Ok(0)
}

/// Print a list's subscribers as CSV.
#[command("mailing-list:export")]
pub async fn export(
    /// The list's key.
    list: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let list = lists::get(&list).await?;
    let mut csv = Vec::new();
    let rows = export_csv(&list, &mut csv).await?;
    for line in String::from_utf8_lossy(&csv).lines() {
        console.line(line);
    }
    console.info(format!("{rows} subscribers."));
    Ok(())
}

/// Start sending a draft campaign.
#[command("mailing-list:send")]
pub async fn send(
    /// The campaign's id.
    campaign: i64,
    console: &mut Console,
) -> laravel::Result<()> {
    let campaign = Campaign::find_or_fail(campaign).await?;
    campaign.send().await?;
    console.success(format!(
        "Campaign {} \"{}\" is going out.",
        campaign.id, campaign.subject
    ));
    Ok(())
}

/// Show where a campaign's deliveries stand.
#[command("mailing-list:status")]
pub async fn status(
    /// The campaign's id.
    campaign: i64,
    console: &mut Console,
) -> laravel::Result<()> {
    let campaign = Campaign::find_or_fail(campaign).await?;
    let stats = campaign.stats().await?;
    console.table(
        ["Campaign", "Status", "Pending", "Unknown", "Sent", "Failed", "Skipped"],
        [[
            format!("{} {}", campaign.id, campaign.subject),
            format!("{:?}", campaign.status).to_lowercase(),
            stats.pending.to_string(),
            stats.sending.to_string(),
            stats.sent.to_string(),
            stats.failed.to_string(),
            stats.skipped.to_string(),
        ]],
    );
    if stats.sending > 0 {
        console.note(
            "Unknown deliveries",
            "A worker stopped while mailing these, so they may or may not have gone out. If no \
             worker is still on them, `mailing-list:resend-unknown` mails them again.",
        );
    }
    Ok(())
}

/// Mail a campaign's unknown deliveries again. Their subscribers may get the mail twice.
#[command("mailing-list:resend-unknown")]
pub async fn resend_unknown(
    /// The campaign's id.
    campaign: i64,
    console: &mut Console,
) -> laravel::Result<()> {
    let queued = Campaign::find_or_fail(campaign).await?.resend_unknown().await?;
    console.success(format!("Queued {queued} deliveries again."));
    Ok(())
}

/// Try the deliveries the mailer refused again.
#[command("mailing-list:retry-failed")]
pub async fn retry_failed(
    /// The campaign's id.
    campaign: i64,
    console: &mut Console,
) -> laravel::Result<()> {
    let queued = Campaign::find_or_fail(campaign).await?.retry_failed().await?;
    console.success(format!("Queued {queued} deliveries again."));
    Ok(())
}

/// Never mail an address again, from any list.
#[command("mailing-list:suppress")]
pub async fn suppress(
    /// The address.
    email: String,
    /// Why, for people.
    #[arg(long)]
    note: Option<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = Email::parse(&email)?;
    if Suppression::first_where(Suppression::email.eq(email.as_str()))
        .await?
        .is_none()
    {
        create!(Suppression {
            email: email.as_str(),
            reason: SuppressionReason::Manual,
            note,
        })
        .await?;
    }
    console.success(format!("{email} gets no more mail."));
    Ok(())
}

/// Delete subscriptions nobody confirmed within `MAILING_LIST_PRUNE_PENDING_DAYS`. Schedule it
/// daily.
#[command("mailing-list:prune")]
pub async fn prune(console: &mut Console) -> laravel::Result<()> {
    let days = i64::from(config().prune_pending_days);
    let deleted = Subscriber::query()
        .filter(Subscriber::status.eq(Status::Pending) & Subscriber::requested_at.lt(laravel::now().minus(days.days())))
        .delete()
        .await?;
    console.success(format!("Deleted {deleted} unconfirmed subscriptions."));
    Ok(())
}
