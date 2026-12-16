---
title: Pages and emails of your own
summary: Replace the built-in pages and emails of a mailing list with your own views.
order: 9
---

# Pages and emails of your own

The package brings plain pages and emails. To change one, put a file of the same name in `resources/views/vendor/mailing-list/`:

| View | What it shows |
|---|---|
| `layout.html` | The frame of the pages |
| `confirmed.html` | Subscription confirmed |
| `confirm-expired.html` | The confirmation link expired or was altered |
| `unsubscribe.html` | The "Unsubscribe?" button |
| `unsubscribed.html` | Unsubscribed |
| `subscribed.html` | The htmx fragment of the subscribe route |
| `mail/confirm.html` | The built-in confirmation email |
| `mail/campaign.html` | The frame and footer of campaign emails |

Begin from [the package's own](https://github.com/axvilab/laravel-mailing-list-rs/tree/main/resources/views).

The subject of the confirmation is the setting `MAILING_LIST_CONFIRM_SUBJECT`.
