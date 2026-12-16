---
title: Events
summary: The events Laravel Mailing List sends when people subscribe, confirm or leave and when a campaign is done.
order: 3
---

# Events

| Event | When |
|---|---|
| `SubscriptionRequested` | Someone asked to subscribe and was sent the confirmation |
| `Confirmed` | Someone confirmed |
| `Unsubscribed` | Someone left a list |
| `Forgotten` | A subscription was erased |
| `CampaignFinished` | Every copy of a campaign is done, with counts |

They are in `laravel_mailing_list::events`. Listen to them to keep a CRM in step or to count sign-ups:

```rust
#[listener]
pub async fn count_the_confirmed(event: Event<Confirmed>) -> laravel::Result<()> {
    let list = &event.list;
    // …
    Ok(())
}
```
