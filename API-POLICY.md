# Public API Policy

## Principles

OpenRadio-Network intends to provide free access to eligible public reference
data without requiring a paid subscription. The API should be documented,
versioned, and usable by independent developers.

## Public and restricted data

Only data that OpenRadio-Network has the right to publish may be exposed
through public endpoints. Licensed, private, provider-restricted, or personal
data must remain subject to its applicable permissions and access controls.

## Access and fair use

- Document rate limits and pagination.
- Do not require payment to unlock ordinary access to eligible public data.
- Apply transparent abuse controls to protect service availability.
- Identify optional API keys as usage identification or higher-volume controls,
  not as a hidden requirement for normal public access.
- Publish changes and deprecation schedules.

## Stability

Use versioned endpoints and publish an OpenAPI specification. Breaking
changes should be announced with a reasonable migration period where feasible.

## Bulk exports

Offer exports for eligible datasets where technically and legally practical.
Exports must retain attribution and applicable license metadata.

## Availability

Unless a separate agreement says otherwise, the public API is provided on a
best-effort community basis without a guaranteed service level.
