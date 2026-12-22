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

## In other languages

The pages, the emails and the answers of the subscribe route are translated by your application's
[`lang` files](https://github.com/laravel/rust-framework/blob/0.x/docs/localization.md). The package brings English only. Copy
these texts into, say, `lang/es.json` and fill them in; an empty one stays English:

```json
{
    "Confirm your subscription to {list}": "",
    "Hi :name, please confirm your subscription": "",
    "Please confirm your subscription": "",
    "You asked to get :list. Confirm it's you, and you're in:": "",
    "Confirm subscription": "",
    "The link works for :count days. If you didn't ask for this, ignore this email and you won't hear from us.": {
        "one": "",
        "other": ""
    },
    "You're subscribed": "",
    "Thank you for confirming. :email will now get :list.": "",
    "This link has expired": "",
    "Confirmation links work for a limited time. Subscribe to :list again and we'll send you a fresh one.": "",
    "Confirmation links work for a limited time. Subscribe again and we'll send you a fresh one.": "",
    "Unsubscribe": "",
    "Unsubscribe from :list?": "",
    ":email will stop getting these emails.": "",
    "You're unsubscribed": "",
    ":email no longer gets :list.": "",
    ":email no longer gets :list. Sorry to see you go.": "",
    "You get this because you subscribed to :list.": "",
    "Unsubscribe from :list:": "",
    "Almost there: check your inbox and confirm your subscription.": "",
    "You're already subscribed.": ""
}
```

A page is in the language of the request. An email is in the subscriber's, when you gave it with
`Subscription::locale(..)`, and otherwise in the language of the request that sent it. For
a number of days, write the forms your language has, such as `one`, `few` and `other`.

Texts of your own, such as the body of a campaign, go out as you wrote them. A subject you set in
`MAILING_LIST_CONFIRM_SUBJECT` can be translated too: it is its own key.

A text whose English has an apostrophe goes into the page as HTML, so write `&amp;` for an `&` in its translation.
