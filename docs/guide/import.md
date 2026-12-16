---
title: Import and export
summary: Move subscribers in and out of a list as CSV.
order: 6
---

# Import and export

```shell
laravel mailing-list:import blog subscribers.csv --subscribed
laravel mailing-list:import blog subscribers.csv --send-confirmation
laravel mailing-list:export blog > blog.csv
```

The file needs a column `email` and may have `name` and `locale`.

Say how the people agreed:

- `--subscribed` when you have their consent already, for example from another service. They are on the list at once and get no email.
- `--send-confirmation` to ask them. Each new person gets the confirmation email.

Lines without a good address are listed with their numbers. People who are on the list already stay as they are, and so do
[addresses that get nothing](suppression.md).

The same functions are in `laravel_mailing_list::transfer`.
