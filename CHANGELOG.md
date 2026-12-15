# Changelog

## Unreleased

### Added

- `Event` resource (`list`, `list_with_paginator`, `retrieve`) with a typed `EventType` and the
  related object deserialized into `EventObject`.
- `WebhookEndpoint` resource (`create`, `list`, `list_with_paginator`, `retrieve`, `delete`).
- `Webhook` resource (`list`, `list_with_paginator`, `retrieve`, `replay`).
- `Webhook::construct_event` to verify the `Pin-Signature` header of incoming webhook requests and
  parse the body into an `Event`.
- `examples/webhook-rocket`, a Rocket server receiving Pin Payments webhooks.

### Fixed

- Paginators now start at page 1 (Pin Payments pages are 1-indexed) and no longer stop after the
  first page for endpoints whose pagination omits `next` (plans, subscriptions).
- `SortDirection` is sent as `1` / `-1` as the API expects, instead of `Asc` / `Desc`.
- Charge and transfer search now send the sort field as `sort` (was `sort_by`, which the API ignored).
- Search `start_date` / `end_date` are sent in the documented `YYYY/MM/DD` format.
- `Card` deserialization no longer fails for Apple Pay, Google Pay and network token cards, which
  return a null cardholder name and address.

### Breaking

- `ChargeSearchParams.sort_by` / `TransferSearchParams.sort_by` renamed to `sort`.
- `ChargeSearchParams` / `TransferSearchParams` `start_date` and `end_date` are now `Option<time::Date>`.
- `Card.name`, `address_line1`, `address_city` and `address_country` are now `Option<String>`.
- The per-resource `SortByField` enums are renamed to `ChargeSortField`, `TransferSortField` and
  `DisputeSortField` so they can be named from outside the crate (the old glob re-exports were ambiguous).
- Removed `ChargeSortField::CapturedAt`, which is not a documented sort option.

## 0.1.0 (2023-12-31)

- Initial release.
