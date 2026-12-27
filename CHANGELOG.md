# Changelog

All notable changes to this package are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the package follows
[Semantic Versioning](https://semver.org/).

## [0.6.0] - 2026-12-27

### Changed

- Laravel Rust 0.7 is required.

## [0.5.0] - 2026-12-22

### Added

- The pages, the emails and the answers of the subscribe route are translated by the application's `lang` files, with
  the English texts as the keys. The confirmation and the campaigns go out in the subscriber's language, when it is known.

### Changed

- Laravel Rust 0.5 is required.

## [0.4.3] - 2026-12-17

### Added

- `Campaign::preview`: the mail as a person would get it, for a preview page or a test copy to yourself.

## [0.4.2] - 2026-12-17

### Fixed

- The subscribe form answers an address without a dot in its domain, such as `ann@localhost`, with an
  error under the field instead of a server error.

## [0.4.1] - 2026-12-17

### Changed

- The documentation is in pages, in `docs/`, and the README is a short start. A test checks the code
  they show.

## [0.4.0] - 2026-12-16

### Added

- `mailing-list:import --isolated` skips the import while another one runs.

### Changed

- Requires Laravel Rust 0.4. Applications on 0.3 stay on laravel-mailing-list 0.3.
- The `template-engine` feature requires laravel-template-engine 0.7.

## [0.3.0] - 2026-12-09

### Changed

- Requires Laravel Rust 0.3 and, with the `template-engine` feature, laravel-template-engine 0.6.
  Applications on Laravel Rust 0.2 stay on laravel-mailing-list 0.2.

## [0.2.0] - 2026-12-04

### Changed

- Requires `laravel-rust` 0.2 and, with the `template-engine` feature, laravel-template-engine 0.5.
  Applications on laravel-rust 0.1 stay on laravel-mailing-list 0.1.

## [0.1.0] - 2026-12-04

### Added

- Lists declared in code, kept in the application's database (`List::local`) or in a Mailchimp
  audience (`List::mailchimp`, feature `mailchimp`), behind one API: `subscribe`, `unsubscribe`,
  `status`, `is_subscribed`, `forget`.
- Double opt-in with signed, expiring confirmation links, a consent record (source, IP, times),
  and at most one confirmation email every 10 minutes per address.
- `POST /{prefix}/{list}/subscribe` for forms, with a rate limit, answering forms, htmx and JSON.
- One-click unsubscribe: signed links, a page with a button, and a CSRF-free `POST` for Gmail's
  and Yahoo's `List-Unsubscribe-Post`.
- Campaigns in Markdown or HTML, rendered per subscriber, sent from queued jobs that never mail
  anyone twice, with a rate limit across workers, cancelling, statistics, and commands for copies
  a crash left unknown and copies the mailer refused.
- A suppression list checked at subscribe time and before each send.
- laravel-template-engine (feature `template-engine`): the confirmation email and campaigns from
  templates people edit, in each subscriber's language.
- CSV import and export, and the commands `mailing-list:import`, `export`, `send`, `status`,
  `resend-unknown`, `retry-failed`, `suppress` and `prune`.
- Events: `SubscriptionRequested`, `Confirmed`, `Unsubscribed`, `Forgotten`, `CampaignFinished`.
