---
title: Permit intake guide
owner: Building services
---

# Permit intake guide

This guide describes how a **building permit** moves from *application* to ***final inspection***. It applies to all offices that use the online portal, and replaces the version of March 2025.

Applicants can find the [fee schedule](https://example.org/fees "Fees for 2026") online, or write to <permits@example.org>. The old form ~~BP-12~~ is no longer accepted; use `BP-14` instead. See also [the handbook][handbook] and https://example.org/portal.

## Before you start

Check three things before you open a new record:

- The **parcel number** is on the application and matches the county's records, so the assessor can find the property without a second request
- The contractor has a valid license
  - Look it up in the state register
  - Note the expiration date
    - Licenses that end within 30 days need a reminder
- The fee is paid

### Tasks for the first day

- [x] Assign a plan reviewer
- [ ] Schedule the site visit
- [ ] Send the *welcome letter* to the applicant

1. Open the record.
1. Choose the permit type.
   Residential permits need no further step.
1. Attach the drawings:
   1. Site plan
   2. Floor plan

> **Note:** A permit without an inspection within 180 days expires.
> The applicant can ask for *one* extension.
>
> > This rule comes from section 105.5 of the building code.

## Fees and review times

| Permit type | Base fee | Review time | Comments |
| :--- | ---: | :---: | --- |
| Residential | $180.00 | 5 days | Includes **one** inspection |
| Commercial | $1,250.00 | 15 days | Plans need the seal of an engineer, and a second review by the fire department when the building has more than two floors |
| Demolition | $95.00 | 3 days | Needs `ASB-1` for asbestos |

Look up open permits with this query:

```sql
SELECT number, status, issued_on
FROM permits
WHERE status = 'Open'
  AND issued_on < '2026-01-01';
```

***

Photos
------

![The new counter at city hall](images/counter.jpg)

Press Ctrl\*Shift to select. A footnote[^1] and <kbd>Enter</kbd> show as they are.

<!-- Reviewed by the clerk -->

[^1]: Added in June.

[handbook]: https://example.org/handbook

#### Contact

Ask the front desk.
