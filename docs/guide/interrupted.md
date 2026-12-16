---
title: When sending is interrupted
summary: Why nobody gets a campaign twice, and what to do with copies whose fate is unknown.
order: 4
---

# When sending is interrupted

Each person's copy is a row in the database. A worker takes the row before it sends the email, so a crash, a deploy or a job that
runs twice doesn't send it twice. After a restart the workers go on with the rows that are left.

## Copies nobody is sure about

One moment can't be covered: the worker gave the email to the mailer and stopped before it wrote that down. The email may have gone or
not. Such copies are "unknown", and the campaign waits for you:

```shell
laravel mailing-list:status 1
laravel mailing-list:resend-unknown 1
```

`resend-unknown` sends them again. A few people may then get the email twice, so it is your decision. Run it when no worker is
still at them.

## Copies the mailer refused

```shell
laravel mailing-list:retry-failed 1
```
