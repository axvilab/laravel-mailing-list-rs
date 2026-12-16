---
title: Addresses that get nothing
summary: Keep bounced and complaining addresses from getting mail from any list.
order: 5
---

# Addresses that get nothing

An address on the suppression list gets nothing from any list, even if it subscribes again:

```shell
laravel mailing-list:suppress ann@example.com --note="Asked by phone"
```

Your mail provider tells you about addresses that bounce or complain, usually with a webhook. Add them there:

```rust
create!(Suppression { email: "ann@example.com", reason: SuppressionReason::Bounce }).await?;
```

Writing on to addresses that bounce hurts how all your mail is delivered, so this is worth doing.

The subscribe form gives such an address the same answer as any other, so nobody can learn who is on the list.
