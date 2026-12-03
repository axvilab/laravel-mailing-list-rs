//! Moving subscribers in and out of a `local` list as CSV.

use std::io::{Read, Write};

use laravel::model::{create, update};
use serde::Deserialize;

use crate::email::Email;
use crate::lists::{Driver, ListHandle, Subscription};
use crate::models::{Status, Subscriber, Suppression};

/// What an import does with the people it adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    /// You hold their consent from before, such as a Mailchimp export of confirmed members:
    /// they are subscribed at once and get no email.
    Subscribed,
    /// Ask them: each new person gets the confirmation email and is pending until they confirm.
    SendConfirmation,
}

/// What an import did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// New subscribers, subscribed or pending.
    pub added: u64,
    /// Already on the list and subscribed: left as they were.
    pub unchanged: u64,
    /// On the suppression list: left out.
    pub suppressed: u64,
    /// Rows that aren't an email address, with their line number.
    pub invalid: Vec<(u64, String)>,
}

#[derive(Deserialize)]
struct Row {
    email: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    locale: Option<String>,
}

/// Imports CSV with an `email` column, and optionally `name` and `locale`, into `list`.
///
/// # Errors
///
/// When the list isn't `local`, the CSV has no `email` column, or the database or the queue fails.
pub async fn import_csv(list: &ListHandle, input: impl Read, mode: ImportMode) -> laravel::Result<ImportReport> {
    local_only(list)?;
    let mut reader = csv::ReaderBuilder::new().trim(csv::Trim::All).from_reader(input);
    let headers = reader.headers().map_err(csv_error)?.clone();
    if !headers.iter().any(|header| header.eq_ignore_ascii_case("email")) {
        return Err(laravel::Error::msg("the CSV needs an `email` column"));
    }
    let lowercase: csv::StringRecord = headers.iter().map(str::to_lowercase).collect();
    reader.set_headers(lowercase);

    let mut report = ImportReport::default();
    for (index, record) in reader.deserialize::<Row>().enumerate() {
        let line = index as u64 + 2;
        let row = match record {
            Ok(row) => row,
            Err(error) => {
                report.invalid.push((line, error.to_string()));
                continue;
            }
        };
        let Ok(email) = Email::parse(&row.email) else {
            report.invalid.push((line, row.email));
            continue;
        };
        if Suppression::first_where(Suppression::email.eq(email.as_str()))
            .await?
            .is_some()
        {
            report.suppressed += 1;
            continue;
        }
        let name = row.name.filter(|name| !name.is_empty());
        let locale = row.locale.filter(|locale| !locale.is_empty());
        let existing =
            Subscriber::first_where(Subscriber::list.eq(&list.config().key) & Subscriber::email.eq(email.as_str()))
                .await?;
        if existing.as_ref().is_some_and(|s| s.status == Status::Subscribed) {
            report.unchanged += 1;
            continue;
        }
        match mode {
            ImportMode::SendConfirmation => {
                let mut subscription = Subscription::new(email.as_str()).source("import");
                if let Some(name) = name {
                    subscription = subscription.name(name);
                }
                if let Some(locale) = locale {
                    subscription = subscription.locale(locale);
                }
                list.subscribe(subscription).await?;
            }
            ImportMode::Subscribed => match existing {
                Some(mut subscriber) => {
                    update!(subscriber {
                        status: Status::Subscribed,
                        consent_source: "import",
                        confirmed_at: laravel::now(),
                        unsubscribed_at: None::<laravel::time::Timestamp>,
                    })
                    .await?;
                }
                None => {
                    create!(Subscriber {
                        list: &list.config().key,
                        email: email.as_str(),
                        name,
                        locale,
                        status: Status::Subscribed,
                        consent_source: "import",
                        requested_at: laravel::now(),
                        confirmed_at: laravel::now(),
                    })
                    .await?;
                }
            },
        }
        report.added += 1;
    }
    Ok(report)
}

/// Writes every subscriber of `list` as CSV: `email,name,locale,status,consent_source,confirmed_at`.
/// Returns how many rows it wrote.
///
/// # Errors
///
/// When the list isn't `local`, or the database or the writer fails.
pub async fn export_csv(list: &ListHandle, output: impl Write) -> laravel::Result<u64> {
    use laravel::stream::TryStreamExt;

    local_only(list)?;
    let mut writer = csv::Writer::from_writer(output);
    writer
        .write_record(["email", "name", "locale", "status", "consent_source", "confirmed_at"])
        .map_err(csv_error)?;
    let mut pages = Subscriber::query()
        .filter(Subscriber::list.eq(&list.config().key))
        .chunk_by_id(500);
    let mut written = 0;
    while let Some(page) = pages.try_next().await? {
        for subscriber in page {
            let status = match subscriber.status {
                Status::Pending => "pending",
                Status::Subscribed => "subscribed",
                Status::Unsubscribed => "unsubscribed",
            };
            writer
                .write_record([
                    subscriber.email.as_str(),
                    subscriber.name.as_deref().unwrap_or_default(),
                    subscriber.locale.as_deref().unwrap_or_default(),
                    status,
                    subscriber.consent_source.as_deref().unwrap_or_default(),
                    &subscriber.confirmed_at.map_or_else(String::new, |at| at.to_string()),
                ])
                .map_err(csv_error)?;
            written += 1;
        }
    }
    writer.flush().map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(written)
}

fn local_only(list: &ListHandle) -> laravel::Result<()> {
    if list.config().driver == Driver::Local {
        return Ok(());
    }
    Err(laravel::Error::msg(format!(
        "the mailing list `{}` keeps its subscribers in another service: import and export there",
        list.config().key
    )))
}

#[allow(clippy::needless_pass_by_value)] // used as `map_err(csv_error)`
fn csv_error(error: csv::Error) -> laravel::Error {
    laravel::Error::msg(format!("the CSV can't be read: {error}"))
}
