# Acceptable Use Policy

Effective date: December 28, 2026
Last updated: December 28, 2026

## Key points

- This policy applies to Inkling Cloud, hosted web apps, and shared links (`app.getinkling.dev/s/<slug>#<key>`). It does not restrict what you do locally with the MIT-licensed desktop app on your own device.
- Illegal material, child sexual abuse material (CSAM), malware, copyright infringement, harassment, and infrastructure abuse are strictly prohibited.
- Shared Space links are for sharing curated personal collections, not for operating a public file host, piracy mirror, or high-bandwidth CDN.
- Because we can inspect shared slugs or receive external abuse reports even when Zero-Knowledge E2EE is enabled, we may immediately disable shared links or suspend accounts to stop harm or comply with law.

## 1. Scope and Applicability

1.1 This Acceptable Use Policy ("AUP") is incorporated by reference into the Inkling Terms of Service (`/legal/terms`) and is issued by the maintainers of the inkling open-source project ("the inkling maintainers", "we", "us").

1.2 This AUP governs your use of Inkling Cloud, `app.getinkling.dev`, `cloud.getinkling.dev`, shared Space links, and our release and website infrastructure. Your local, offline use of the open-source inkling desktop application on your own machine is governed solely by the MIT License (`/legal/open-source`).

## 2. Prohibited Content

You may not upload, synchronize, store on Inkling Cloud, or publish via a shared Space link any content that:

- (a) depicts, promotes, or facilitates child sexual abuse material (CSAM) or child sexual exploitation and abuse (CSAE), which results in immediate account termination and reporting to relevant authorities such as NCMEC or applicable national reporting centers;
- (b) infringes, misappropriates, or violates any copyright, trademark, patent, trade secret, right of privacy, or right of publicity of any third party;
- (c) constitutes or distributes malware, ransomware, spyware, credential harvesters, exploit kits, phishing pages, or command-and-control payloads;
- (d) incites violence, promotes terrorism or violent extremism, contains credible threats of physical harm, or publishes another person's private sensitive information ("doxxing") without authorization;
- (e) consists of non-consensual intimate imagery; or
- (f) is otherwise unlawful under applicable law in the jurisdiction where the content is hosted or accessed.

## 3. Prohibited Conduct and Infrastructure Abuse

You may not, directly or indirectly:

- (a) use shared Space links (`app.getinkling.dev/s/<slug>#<key>`) as a general-purpose file host, hotlinking CDN, pirated media distribution point, or bulk download mirror;
- (b) circumvent or attempt to bypass storage quotas, rate limits, invite-code restrictions, authentication controls, or regional routing rules;
- (c) probe, scan, vulnerability-test, or disrupt Inkling Cloud servers, APIs, or edge infrastructure without prior written authorization (good-faith vulnerability reports should follow our `/security` disclosure process);
- (d) launch automated scraping, credential stuffing, denial-of-service traffic, or excessive API polling against Inkling Cloud or `dl.getinkling.dev`;
- (e) impersonate the inkling maintainers, other users, or third parties, or create multiple accounts to evade suspension or abuse beta quotas; or
- (f) resell, sublicense, or commercially redistribute Inkling Cloud storage or sync bandwidth to third parties.

## 4. Shared Space Responsibilities

4.1 When you create a shared Space link, the decryption key is embedded in the URL fragment (`#key`) so browsers do not transmit it to our servers. You remain solely responsible for whom you share the complete URL with, for keeping links private where appropriate, and for revoking shared links when they should no longer be accessible.

4.2 Even under Zero-Knowledge E2EE, if a shared link is reported for abuse, unlawful content, or copyright infringement, we retain full technical and legal authority to disable the shared slug, purge the associated encrypted blobs, or suspend the publishing account.

## 5. Enforcement and Reporting

5.1 We may investigate suspected violations of this AUP and take action without prior notice where necessary to prevent ongoing harm, protect infrastructure, or comply with legal obligations. Actions may include disabling a shared Space link, throttling bandwidth, suspending synchronization, or permanently terminating an Inkling Cloud account.

5.2 Where lawful and practical, we will notify the affected account holder of enforcement actions so they can review or export their local copy.

5.3 To report abuse, contact `legal@getinkling.dev` (pending email activation). Until email routing is active, report urgent safety or security issues privately through GitHub Security Advisories at `github.com/getinkling/inkling/security/advisories/new`. Do not post unlawful material or personal data in public GitHub issues.
