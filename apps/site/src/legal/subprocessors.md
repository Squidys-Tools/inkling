# Subprocessors & Infrastructure Notice

**Last updated:** December 27, 2026
**Effective date:** December 28, 2026

## Key points

- Inkling Cloud Library Data is stored on self-operated infrastructure in the storage region you select. Currently only Americas is available.
- Third-party providers are used for content delivery and downloads, static marketing site hosting, EU-hosted feature flags and aggregate web diagnostics, and public source code and release distribution. None of them receives readable Library Data.
- The inkling desktop app, CLI, and browser extension send no data to us, apart from update requests to `dl.getinkling.dev` that carry no tracking identifiers.
- We give at least 30 days' notice of new subprocessor categories that will process Inkling Cloud account or Library Data, where practicable.

## 1. Scope and purpose

1.1. This Notice is provided by the maintainers of the inkling open-source project (the "**inkling maintainers**", "**we**", "**us**", "**our**"). inkling is an independent open-source project operated by its maintainers. It is not a registered company or corporation. This Notice describes the categories of service providers ("**subprocessors**") that we use to operate the inkling Websites, the Software update service, and Inkling Cloud, and the infrastructure on which those services run.

1.2. This Notice is provided for transparency and to meet our obligation to disclose the recipients or categories of recipients of personal data under Article 13(1)(e) GDPR and similar laws. It supplements our [Privacy Policy](privacy.md).

1.3. We disclose subprocessors by category. On request to `privacy@getinkling.dev`, we will identify the specific providers that have processed your personal data, in accordance with your right of access.

## 2. How we select and manage subprocessors

2.1. Before engaging a subprocessor, we assess its security practices, data protection commitments, and processing locations relative to the data it will receive.

2.2. Each subprocessor that processes personal information on our behalf is bound by a written agreement that requires it to: process data only on our documented instructions; maintain confidentiality; implement appropriate technical and organizational security measures; notify us of security incidents without undue delay; assist us in meeting data subject requests; and delete or return data at the end of the engagement. Where a subprocessor processes personal data from the EEA or UK outside an adequate jurisdiction, the agreement includes the applicable Standard Contractual Clauses or UK International Data Transfer Addendum.

2.3. We give each subprocessor access only to the data it needs for its function.

2.4. We remain responsible for our subprocessors' processing of personal information on our behalf, as required by applicable law.

## 3. Subprocessor categories

| Category | Function | Personal data processed | Library Data | Location | Applies to |
| --- | --- | --- | --- | --- | --- |
| **(a) Core Cloud Sync & Encrypted Object Storage** | Hosting the Inkling Cloud application, account database, sync service, and encrypted object storage | Account information, device and sync records, technical logs, encrypted Library Data and Shared Space content | Stored. Readable by service systems under Managed Encryption; ciphertext only under Zero-Knowledge E2EE. Shared Space content is encrypted with a key held in the link fragment. | Self-operated regional infrastructure in the Americas region (located in Canada and/or the United States) | Inkling Cloud |
| **(b) Content Delivery & Release Downloads** | Global edge network providing TLS termination, DDoS and bot protection, caching of static assets, and delivery of `dl.getinkling.dev` | IP address, user agent, request metadata, security signals. Encrypted payloads in transit. | Transits encrypted traffic only. Does not store readable Library Data. | Global edge locations | Websites, Inkling Cloud, Software updates |
| **(c) Static Marketing Site Hosting** | Hosting and serving `getinkling.dev` | IP address, user agent, request metadata | None | As operated by the provider | `getinkling.dev` only |
| **(d) Feature Flags & Aggregate Web Diagnostics** | Evaluating feature flags and collecting aggregate performance and error diagnostics on web properties | IP address (transient), user agent, page and event metadata, any pseudonymous identifier stored with consent where required | Never | European Union | `getinkling.dev`, `app.getinkling.dev` web pages only. Not the desktop app, CLI, or extension. |
| **(e) Source Code & Release Mirrors** | Hosting the public repository at `github.com/getinkling/inkling`, issue tracking, security advisories, and release distribution | Information you choose to provide when interacting with the repository, which is governed by the platform's own terms and privacy policy. Download request metadata processed by the platform. | None | As operated by the platform | Software source and releases |

3.1. **Clarification on category (a).** "Self-operated" means the Inkling Cloud application and storage stack is operated and administered by us. The underlying data centre facilities, hardware, power, and network connectivity may be provided by third-party facility or infrastructure providers, which act under contract and do not have logical access to data.

3.2. **Clarification on category (e).** The public code hosting platform acts as an independent controller of data you provide when you hold an account on, or interact with, that platform. Public contributions, issues, and comments are publicly visible.

## 4. What subprocessors do not receive

4.1. No subprocessor receives Zero-Knowledge E2EE keys, 24-word recovery keys, or Shared Link fragment keys.

4.2. No subprocessor other than category (a) stores Library Data in any form. No subprocessor receives Library Data for advertising, analytics, profiling, or machine learning training.

4.3. The Software sends no telemetry to any subprocessor. The browser extension communicates only with the desktop app over `127.0.0.1`.

## 5. Data flows by product

5.1. **Software only (no Inkling Cloud account).** Update checks and downloads from `dl.getinkling.dev` are handled by category (b). Source and release downloads from the public repository are handled by category (e). Saving URLs and playing third-party embeds involve direct connections between your device and third-party websites, which are not our subprocessors.

5.2. **Inkling Cloud.** Categories (a) and (b) process account data, technical logs, and encrypted Library Data. Category (d) applies when you use the web app in a browser.

5.3. **Websites.** Categories (b), (c), and (d).

## 6. International transfers

6.1. Category (a) stores Library Data in the region you select at signup. Currently only Americas is available. Europe and Asia regions are not available yet and may be added based on demand.

6.2. Category (b) operates globally, and requests may be served from the edge location nearest the requester. Category (d) operates in the European Union.

6.3. Transfers are carried out under the safeguards described in Section 10 of the Privacy Policy, including adequacy decisions, Standard Contractual Clauses, and the UK International Data Transfer Addendum.

## 7. Payment processing

7.1. Billing is not active during the invite-only beta, and no payment processor currently receives your data. Before billing begins, we will add a Payment Processing category to this Notice, describing the data processed, and notify account holders as described in Section 8.

## 8. Changes and notification

8.1. We will update this Notice before a new subprocessor category begins processing personal information.

8.2. Where a new category, or a material change to an existing category, involves processing Inkling Cloud account information or Library Data, we will notify Inkling Cloud account holders by email or in-app notice at least 30 days in advance, unless a shorter period is necessary to address an urgent security, availability, or legal requirement, in which case we will notify you as soon as practicable.

8.3. Replacing a provider within an existing category with a provider offering equivalent or stronger protections, in the same or a more protective location, does not constitute a new category. Such changes will be reflected in the "Last updated" date and in our response to access requests under Section 1.3.

## 9. Objections

9.1. If you object to a new or changed subprocessor category, contact `privacy@getinkling.dev` within the notice period. We will consider your objection in good faith. If we cannot address it, you may export Your Content and delete your account before the change takes effect, and if you have prepaid fees for a period extending beyond the effective date, request a prorated refund for the unused portion.

## 10. Contact

Questions about this Notice may be sent to `privacy@getinkling.dev`. That address is pending activation. Until it is active, contact the inkling maintainers through GitHub Issues at `github.com/getinkling/inkling/issues`, or, for confidential matters, privately through GitHub Security Advisories at `github.com/getinkling/inkling/security/advisories/new`. Do not include personal information, copyright-protected material, or vulnerability details in a public GitHub issue. Security vulnerabilities should always be reported through GitHub Security Advisories.
