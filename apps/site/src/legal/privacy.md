# Privacy Policy

**Last updated:** December 27, 2026
**Effective date:** December 28, 2026

## Key points

- The inkling desktop app, CLI, and browser extension store your library on your own device. We do not receive your library, and the software contains no telemetry, analytics, or account requirement.
- Inkling Cloud is an optional, invite-only hosted service. If you use it, we process account data, technical logs, and your synced library. Under Zero-Knowledge End-to-End Encryption, we process only encrypted data that we cannot read.
- We do not sell personal information, share it for cross-context behavioural advertising, or use it to train machine learning models.
- You can access, correct, export, and delete your data. Rights under GDPR (EU/UK), CCPA/CPRA (California), and other applicable laws are described in Section 11.

## 1. Who we are and scope of this Policy

1.1. This Privacy Policy is provided by the maintainers of the inkling open-source project (the "**inkling maintainers**", "**we**", "**us**", "**our**"). inkling is an independent open-source project operated by its maintainers. It is not a registered company or corporation. This Policy explains how we collect, use, disclose, and protect personal information in connection with:

(a) the inkling desktop application, command-line interface (CLI), and browser extension (together, the "**Software**");
(b) the Inkling Cloud hosted service, including desktop sync, the web application at `app.getinkling.dev`, and read-only shared spaces at `app.getinkling.dev/s/<slug>` (together, "**Inkling Cloud**");
(c) the website at `getinkling.dev` and the release download service at `dl.getinkling.dev` (together, the "**Websites**").

1.2. For personal information processed through Inkling Cloud and the Websites, we are the controller (GDPR) and, to the extent the CCPA/CPRA applies to us, the business (CCPA/CPRA).

1.3. This Policy does not apply to third-party websites you save into your library, third-party media embeds you choose to play, the public code hosting platform where our source code is published, or any other service we do not control. Those services are governed by their own privacy policies.

1.4. This Policy should be read together with our [Terms of Service](terms.md), [Cookie & Browser Storage Notice](cookies.md), and [Subprocessors & Infrastructure Notice](subprocessors.md).

## 2. The Software (desktop app, CLI, browser extension)

2.1. **Local storage.** The Software stores your library in a SQLite database and a local assets folder on your device. We have no access to that data. You are responsible for securing and backing up your device and its contents.

2.2. **No telemetry, no accounts.** The Software does not collect usage analytics, crash reports, device identifiers, or advertising identifiers, and does not require an account. If you do not use Inkling Cloud, we do not collect personal information from your use of the Software, apart from the update check described in Section 2.3(c).

2.3. **Network connections.** The Software makes network connections only in the following cases:

(a) **Saving a URL.** When you save a URL, your device connects directly to the website at that URL to retrieve its content. That website receives your IP address and standard HTTP request data and processes it under its own policies. We are not a party to that connection.
(b) **Third-party embeds.** When you play embedded media from a third-party platform (for example, YouTube, Vimeo, or X), your device connects to that platform, which may set cookies, collect data, and track viewing under its own policies. Embeds are loaded only when you choose to play them.
(c) **Update checks.** The Software contacts `dl.getinkling.dev` to check for and download updates. These requests contain standard HTTP metadata (IP address, user agent, requested file or version) processed by our content delivery provider. The requests contain no user, account, installation, or device tracking identifier. We use this data only to deliver files, protect the service from abuse, and keep operational logs as described in Section 8.
(d) **Inkling Cloud.** If you sign in to Inkling Cloud, the Software connects to Inkling Cloud as described in Section 3.

2.4. **Browser extension.** The browser extension communicates only with the desktop app on your own device over the loopback address `127.0.0.1`. It does not transmit browsing data, page content, or identifiers to us or to any third party. It acts only on pages you choose to save.

## 3. Personal information we collect through Inkling Cloud

3.1. **Account information.** Email address; password hash or passkey public key credentials; two-factor authentication configuration; selected storage region; invite code; account creation date; account settings; and, if you choose Managed Encryption, the information needed to support account recovery.

3.2. **Library data.** The content you sync to Inkling Cloud, such as saved items, notes, highlights, tags, collections, and assets ("**Library Data**"). How we can process Library Data depends on your encryption mode (Section 4).

3.3. **Shared space data.** For each shared space: its slug, the encrypted content, creation and revocation timestamps, and access request logs (IP address, user agent, timestamp) used for abuse prevention and security. The decryption key in the URL fragment (`#<key>`) is not transmitted to our servers by standard browsers and is not collected by us.

3.4. **Device and sync records.** Records of the devices you connect for sync, such as a device label you choose, client version, and last sync time.

3.5. **Technical and log data.** IP address, user agent, request timestamps, request paths, response codes, authentication events (sign-in, failed sign-in, 2FA changes, password changes), error logs, and storage usage figures.

3.6. **Communications.** Content of messages you send us, including support requests, abuse reports, copyright notices, counter-notices, and privacy requests, along with any contact details you provide.

3.7. **Billing information (when billing is enabled).** Billing is not active during the invite-only beta. When paid plans launch, payments will be handled by a third-party payment processor. We expect to receive only limited billing data from that processor (for example, billing name, country, postal code, tax identifiers where applicable, plan, payment status, and the card brand and last four digits). We will not receive or store full payment card numbers. We will update this Policy and the Subprocessors Notice before billing begins.

3.8. **Sensitive information.** We do not request sensitive personal information. Your Library Data may contain sensitive information if you choose to save it. Under Zero-Knowledge E2EE we cannot read it. Under Managed Encryption we do not analyse, profile, or make inferences from it.

## 4. Encryption modes and what we can access

4.1. **Managed Encryption.** Library Data is encrypted in transit with TLS and encrypted at rest using keys managed by the service. Because the service manages the keys, our systems can technically decrypt Library Data to provide sync, the web app, search, and account recovery. Our personnel do not access Library Data except where (a) you ask us to, for support; (b) it is necessary to investigate a security incident or a credible report of abuse or illegal content; or (c) it is required by law. Such access is restricted to authorized personnel and logged.

4.2. **Zero-Knowledge End-to-End Encryption (E2EE).** Library Data is encrypted on your device before upload using keys derived from secrets that only you hold, including your 24-word recovery key. We store only ciphertext. We have no technical ability to decrypt your Library Data, recover or reset your keys, or produce readable content in response to any request, including legal process.

4.3. **Metadata visible in both modes.** Regardless of encryption mode, we can see the information in Sections 3.1, 3.3 (excluding the key), 3.4, and 3.5, along with operational metadata such as the number and size of encrypted objects, upload and modification timestamps, and quota usage. We need this information to operate the service.

4.4. **Permanent loss under E2EE.** If you use Zero-Knowledge E2EE and lose access to all signed-in devices and your 24-word recovery key, your Library Data cannot be recovered by anyone, including us. See Section 7 of the Terms of Service.

## 5. Personal information we collect through the Websites

5.1. **Delivery logs.** Our content delivery provider processes IP addresses, user agents, and request metadata to serve the Websites and release files, terminate TLS, and protect against denial-of-service and other attacks.

5.2. **Feature flags and aggregate web diagnostics.** On our web properties (the marketing site and the web app), we use an EU-hosted provider for feature flag evaluation and aggregate diagnostics, such as page load performance and error rates. This provider never receives Library Data. Browser storage used for these purposes is described in the Cookie & Browser Storage Notice, and where the law requires consent we ask for it first.

5.3. **No advertising tracking.** We do not use advertising networks, cross-site tracking pixels, or third-party advertising cookies on the Websites or in Inkling Cloud.

## 6. How and why we use personal information

6.1. We use personal information for the purposes below. For individuals in the EEA and UK, the corresponding GDPR legal basis is indicated.

| Purpose | Data used | GDPR legal basis |
| --- | --- | --- |
| Creating and administering your account, authentication, and 2FA | Account, technical | Performance of contract |
| Storing, syncing, and serving your Library Data and shared spaces | Library, shared space, device | Performance of contract |
| Account recovery (Managed Encryption) | Account | Performance of contract |
| Enforcing storage quotas and plan limits | Operational metadata | Performance of contract |
| Delivering software updates and the Websites | Technical, delivery logs | Legitimate interests (operating and securing our services) |
| Security, fraud and abuse prevention, rate limiting, incident response | Technical, shared space logs, account | Legitimate interests (protecting users, the service, and the public); legal obligation where applicable |
| Responding to support requests, abuse reports, and copyright notices | Communications, account | Performance of contract; legitimate interests; legal obligation |
| Service communications (security alerts, changes to terms, beta notices, billing notices) | Account | Performance of contract; legal obligation |
| Feature flags and aggregate diagnostics on web properties | Technical | Legitimate interests, or consent where required for device storage |
| Billing, tax, and accounting (when billing is enabled) | Billing, account | Performance of contract; legal obligation |
| Complying with law, enforcing our Terms, and establishing or defending legal claims | Any relevant data | Legal obligation; legitimate interests |

6.2. **What we do not do.** We do not sell or rent personal information. We do not share personal information for cross-context behavioural advertising. We do not use Library Data for advertising, profiling, or training machine learning models. We do not make decisions based solely on automated processing that produce legal or similarly significant effects on you.

6.3. **Marketing email.** We send product or marketing email only where you have opted in or where the law otherwise permits it, including Canada's Anti-Spam Legislation (CASL). Every such email includes an unsubscribe mechanism. Service and security communications are not marketing and cannot be opted out of while you hold an account.

## 7. How we disclose personal information

7.1. **Service providers.** We disclose personal information to service providers that process it on our behalf under written agreements requiring confidentiality, security, and use only according to our instructions. Categories are listed in the [Subprocessors & Infrastructure Notice](subprocessors.md).

7.2. **Legal requirements.** We may disclose personal information where we believe in good faith that disclosure is required by applicable law, regulation, court order, or other legally binding process. We review requests for legal validity and scope, object to requests we consider overbroad or unlawful, and disclose the minimum required. Unless legally prohibited, or unless notice would create a risk of harm or obstruct an investigation into serious crime, we will notify the affected user before disclosure. Under Zero-Knowledge E2EE we cannot produce readable Library Data.

7.3. **Safety and enforcement.** We may disclose information to the extent reasonably necessary to protect the rights, property, or safety of our users, the public, or us; to investigate and prevent abuse, fraud, or security threats; or to enforce our Terms. Where we become aware of child sexual abuse material, we report it to the appropriate authorities, including the Canadian Centre for Child Protection (Cybertip.ca), the U.S. National Center for Missing & Exploited Children (NCMEC), or law enforcement, as required or permitted by law.

7.4. **Copyright notices.** When we receive a copyright notice concerning your account or shared space, we may forward the notice to you and, where the law requires it, retain records of the forwarding. See Section 11 of the Terms of Service.

7.5. **Transfers to a successor.** If operation of Inkling Cloud is transferred to a successor maintainer, foundation, or legal entity formed to operate inkling or the Service, personal information may be transferred to that successor, subject to confidentiality obligations and to this Policy or equivalent protections. We will notify affected users of any change in control of their personal information.

7.6. **With your direction.** We disclose information when you direct us to, for example when you create a shared space and distribute its link.

## 8. Retention

8.1. We keep personal information only as long as needed for the purposes in Section 6, after which we delete or anonymize it.

| Data | Retention |
| --- | --- |
| Account information and Library Data | Duration of the account. On deletion, removed from active systems within 30 days and from backups within a further 35 days. |
| Shared spaces | Until you revoke them, delete them, or close your account, or until we disable them. Encrypted content follows the deletion schedule above. |
| Server, security, and delivery logs | Up to 90 days, or longer if needed to investigate a specific security incident or abuse case. |
| Communications, abuse reports, copyright notices, counter-notices | Up to 3 years after the matter is closed, or longer where required by law. Records of forwarded notices under the Copyright Act (Canada) are kept for at least 6 months, or 1 year if the copyright owner starts proceedings. |
| Billing and tax records (once billing is active) | As required by tax and accounting law, generally 6 to 7 years. |
| Data subject to a legal hold or required for legal claims | Until the hold or claim is resolved. |

8.2. Data stored on your own device by the Software is under your control and is not subject to our retention practices.

## 9. Security

9.1. We use administrative, technical, and physical safeguards appropriate to the sensitivity of the information, including TLS for data in transit, encryption at rest, optional Zero-Knowledge E2EE, hashed credentials, support for passkeys and two-factor authentication, least-privilege access controls, and access logging.

9.2. No system is completely secure. You are responsible for protecting your devices, passwords, passkeys, 2FA factors, recovery key, and shared links.

9.3. **Confidentiality incidents.** If a security incident involving personal information presents a real risk of significant harm (PIPEDA), a risk to individuals' rights and freedoms (GDPR), or a comparable risk under other applicable law, we will notify affected individuals and the competent regulators as and when required by law. We keep records of security incidents as required by applicable law.

9.4. **Reporting vulnerabilities.** Report suspected vulnerabilities through GitHub Security Advisories at `github.com/getinkling/inkling/security/advisories/new`, or to `security@getinkling.dev` once that address is active (see Section 16).

## 10. Storage location and international transfers

10.1. **Regional storage.** At signup you select the storage region for your Inkling Cloud Library Data. Currently only **Americas** is available. Europe and Asia regions are not available yet and may be added based on demand. We do not move Library Data out of your selected region except as needed for content delivery of encrypted objects, security, or legal compliance.

10.2. **Transfers.** The inkling maintainers may be located in, and our service providers may process personal information in, Canada, the United States, the European Union, and other jurisdictions where they or their edge networks operate. Personal information transferred to another jurisdiction may be accessible to that jurisdiction's courts, law enforcement, and national security authorities.

10.3. **Safeguards.** For transfers of personal data from the EEA, UK, or Switzerland, we rely on adequacy decisions where available, and otherwise on the European Commission's Standard Contractual Clauses, the UK International Data Transfer Addendum, or other lawful transfer mechanisms.

## 11. Your rights

11.1. **Rights available to everyone.** Regardless of where you live, you can:

(a) access and export your Inkling Cloud data through the app's export functions or by request;
(b) correct your account information in the account settings or by request;
(c) delete your Inkling Cloud account and associated data;
(d) unsubscribe from marketing email.

11.2. **EEA, UK, and Switzerland (GDPR / UK GDPR).** You also have the right to restrict processing, to object to processing based on legitimate interests, to data portability, and to withdraw consent at any time without affecting the lawfulness of prior processing. You may lodge a complaint with your local data protection authority or, in the UK, the Information Commissioner's Office.

11.3. **Canada (PIPEDA and substantially similar provincial laws).** You have the right to access and correct your personal information and to withdraw consent, subject to legal and contractual restrictions. You may file a complaint with the Office of the Privacy Commissioner of Canada or the applicable provincial commissioner.

11.4. **California (CCPA/CPRA) and other U.S. states.** To the extent these laws apply to us, you have the right to know the categories and specific pieces of personal information we have collected, its sources, the purposes of collection, and the categories of recipients; to delete; to correct; and to not be discriminated against for exercising your rights. We do not sell or share personal information as those terms are defined under the CCPA/CPRA, and we do not use or disclose sensitive personal information for purposes that would give rise to a right to limit. We treat Global Privacy Control signals as a valid opt-out of sale and sharing. You may use an authorized agent, subject to verification of the agent's authority.

| CCPA category | Collected | Source | Business purpose | Disclosed to |
| --- | --- | --- | --- | --- |
| Identifiers (email, IP address, account ID) | Yes | You; your device | Account, security, service delivery | Service providers |
| Customer records (billing details, once billing is active) | Planned | You; payment processor | Billing, tax | Payment processor |
| Internet or network activity (logs) | Yes | Your device | Security, operations, diagnostics | Service providers |
| User content (Library Data) | Yes (ciphertext only under E2EE) | You | Service delivery | Infrastructure providers |
| Sensitive personal information (account credentials) | Yes | You | Authentication only | Not disclosed |

11.5. **How to exercise your rights.** Use the in-app settings where available, or contact `privacy@getinkling.dev` (see Section 16). We will verify your identity before acting on a request, normally by confirming control of the account email address and, where appropriate, your authentication factors. We respond within 30 days, or within the period required by the applicable law (for example, 45 days under the CCPA/CPRA), and may extend that period where the law allows, with notice to you. Requests are free of charge unless they are manifestly unfounded or excessive.

11.6. **Limits.** We may decline or limit a request where the law permits, for example where fulfilling it would reveal another person's personal information, conflict with a legal obligation, or compromise security. Under Zero-Knowledge E2EE we can provide only encrypted Library Data and the metadata described in Section 4.3. You can decrypt your Library Data using your own devices or recovery key.

## 12. Children

12.1. The Software is general-purpose software. Inkling Cloud is not directed to children and may not be used by anyone under 13, or under any higher minimum age required by local law for consent to data processing in their country (for example, 16 in certain EEA member states), unless a parent or guardian has given any consent required by law. If we learn that we have collected personal information from a child in breach of this Section, we will delete it and close the account. Parents or guardians who believe this has occurred should contact us.

## 13. Privacy contact and representatives

13.1. Privacy questions and requests are handled by the inkling maintainers, who can be reached at `privacy@getinkling.dev` or through the interim channels described in Section 16. Our practices governing personal information, including how we handle complaints, are summarized in this Policy and are available in more detail on request.

13.2. **EU and UK representatives.** During the Americas-only invite-only beta, Inkling Cloud does not target EU or UK markets. Before launching an EU or UK regional offering, we will designate and publish EU and UK representatives under Article 27 where required.

## 14. Complaints

14.1. If you have a concern about our handling of your personal information, please contact us first. We will acknowledge your complaint, investigate it, and give you a written response. If you are not satisfied, you may contact the supervisory authority listed for your region in Section 11.

## 15. Changes to this Policy

15.1. We may update this Policy from time to time. We will post the updated version with a new "Last updated" date. For material changes, we will notify Inkling Cloud account holders by email or in-app notice at least 30 days before the changes take effect, unless a shorter period is required for legal or security reasons. Where a change requires your consent under applicable law, we will ask for it.

## 16. Contact

| Purpose | Contact | Status |
| --- | --- | --- |
| Privacy requests | `privacy@getinkling.dev` | Pending activation |
| Legal notices | `legal@getinkling.dev` | Pending activation |
| Security vulnerabilities | GitHub Security Advisories: `github.com/getinkling/inkling/security/advisories/new` | Active |
| Security (email) | `security@getinkling.dev` | Pending activation |
| Interim contact for all matters | GitHub Issues: `github.com/getinkling/inkling/issues` | Active |

The email addresses above are pending activation. Until they are active, contact the inkling maintainers through GitHub Issues at `github.com/getinkling/inkling/issues`, or, for confidential matters, privately through GitHub Security Advisories at `github.com/getinkling/inkling/security/advisories/new`. Do not include personal information, copyright-protected material, or vulnerability details in a public GitHub issue.
