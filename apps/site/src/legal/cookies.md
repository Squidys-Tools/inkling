# Cookie & Browser Storage Notice

**Last updated:** December 27, 2026
**Effective date:** December 28, 2026

## Key points

- We do not use advertising cookies, cross-site tracking, or third-party marketing pixels on any inkling property.
- The Inkling Cloud web app uses cookies and browser storage that are strictly necessary for sign-in, security, sync, and client-side encryption.
- Feature flag and aggregate diagnostic storage on our web properties is used only with consent where the law requires consent.
- The desktop app and browser extension do not use cookies to track you. Third-party embeds you choose to play may set their own cookies.

## 1. Scope

1.1. This Notice is provided by the maintainers of the inkling open-source project (the "**inkling maintainers**", "**we**", "**us**", "**our**"). inkling is an independent open-source project operated by its maintainers. It is not a registered company or corporation. This Notice explains how we use cookies and similar technologies on `getinkling.dev`, `app.getinkling.dev` (including Shared Spaces at `app.getinkling.dev/s/<slug>`), and `dl.getinkling.dev`, and how the inkling desktop app and browser extension store data locally.

1.2. This Notice supplements our [Privacy Policy](privacy.md). Terms not defined here have the meanings given in the Privacy Policy and [Terms of Service](terms.md).

## 2. What these technologies are

2.1. **Cookies** are small text files that a website stores in your browser and that the browser sends back with later requests to that site.

2.2. **Browser storage** includes `localStorage`, `sessionStorage`, IndexedDB, the Cache API, and service worker storage. These store data in your browser but, unlike cookies, are not automatically sent to servers.

2.3. **URL fragments** are the part of a URL after `#`. Browsers do not include the fragment in requests sent to servers.

2.4. In this Notice, "**storage technologies**" refers to all of the above.

## 3. Categories we use

| Category | Purpose | Where | Consent required? |
| --- | --- | --- | --- |
| **Strictly necessary** | Sign-in sessions, CSRF protection, load balancing, abuse and bot protection, remembering consent choices, and holding encryption keys and an encrypted local cache so the web app can function | `app.getinkling.dev`; CDN-level security on all properties | No. These are exempt from consent because the Service cannot function without them. |
| **Preferences** | Remembering settings you choose, such as theme, layout, or language | `getinkling.dev`, `app.getinkling.dev` | No in most jurisdictions, because they provide a function you request. We use them only after you set a preference. |
| **Feature flags and aggregate diagnostics** | Determining which features are enabled for a browser session, and measuring aggregate page performance and error rates. Provided by an EU-hosted provider. Never receives Library Data. | `getinkling.dev`, `app.getinkling.dev` | Yes, where required by law (including in the EEA and UK) for any storage that is not strictly necessary. |
| **Third-party embed cookies** | Set by third-party media platforms (for example, YouTube, Vimeo, or X) when you choose to play embedded content | Desktop app; web app where embeds are displayed | Controlled by the third party. Embeds load only when you choose to play them. |

3.1. **Not used.** We do not use advertising cookies, retargeting, cross-site tracking, social media tracking pixels, or fingerprinting techniques.

## 4. Storage by property

4.1. **`getinkling.dev` (marketing site).** The site is served as static content. Our content delivery provider may set strictly necessary security cookies to protect against bots and attacks. Feature flag and diagnostic storage may be used only as described in Section 3, subject to consent where required. The site receives no Library Data.

4.2. **`app.getinkling.dev` (web app).** The web app uses:

(a) a secure, `HttpOnly`, `SameSite` session cookie to keep you signed in;
(b) CSRF protection tokens;
(c) browser storage (such as IndexedDB) for encryption key material on devices you have unlocked, and for an encrypted local cache of your library to support sync and performance. Under Zero-Knowledge E2EE, key material derived from your credentials or recovery key is held only in your browser and is never sent to us;
(d) preference storage; and
(e) feature flag and diagnostic storage as described in Section 3.

Signing out clears the session cookie and, where the web app offers it, locally cached key material and library data from that browser. You should sign out and clear site data on shared or public computers.

4.3. **Shared Spaces (`app.getinkling.dev/s/<slug>#<key>`).** The decryption key for a Shared Space is contained in the URL fragment and is processed only in the viewer's browser. Viewing a Shared Space does not require an account. We may use strictly necessary storage for abuse protection. We do not place tracking storage on Shared Space viewers. Note that the full Shared Link, including the key, may be stored in the viewer's browser history, bookmarks, or other software on the viewer's device, outside our control.

4.4. **`dl.getinkling.dev` (downloads and update checks).** The download service does not set tracking cookies. Our content delivery provider may use strictly necessary security mechanisms.

4.5. **Desktop app and CLI.** The desktop app stores your library in a local SQLite database and assets folder, and stores settings locally. These files remain on your device. The app's embedded web views do not contain analytics or tracking scripts from us. If you play a third-party embed, that third party may set cookies within the app's web view, subject to its own policies.

4.6. **Browser extension.** The extension may use the browser's extension storage for its own settings, and communicates only with the desktop app over `127.0.0.1`. It does not set cookies on websites you visit and does not track your browsing.

## 5. Consent and your choices

5.1. **Consent.** Where the law requires consent (including under the EU ePrivacy Directive as implemented in member states, and the UK Privacy and Electronic Communications Regulations), we do not activate non-essential storage technologies until you consent. You can change or withdraw your consent at any time through the cookie or privacy settings link on our web properties. Withdrawing consent does not affect processing carried out before withdrawal.

5.2. **Browser controls.** You can block or delete cookies and site data through your browser settings. Blocking strictly necessary storage on `app.getinkling.dev` will prevent sign-in, sync, and decryption from working.

5.3. **Third-party embeds.** You can avoid third-party embed cookies by not playing embedded content. For control over cookies set by those platforms, refer to their privacy settings.

## 6. Global Privacy Control and Do Not Track

6.1. We treat a Global Privacy Control signal as a request to opt out of the sale or sharing of personal information and of non-essential storage technologies, where applicable law recognizes it. Because we do not sell or share personal information for advertising, the signal does not change how the core Service operates.

6.2. There is no common industry standard for "Do Not Track" signals. We do not engage in cross-site tracking whether or not a Do Not Track signal is sent.

## 7. Retention

7.1. Session cookies expire when you sign out or when the session ends or times out. Persistent storage technologies are kept no longer than necessary for their purpose, and in any case for no more than 13 months for consent-based storage, after which we ask for consent again where required. Browser storage used by the web app remains until you sign out with local data clearing, clear site data, or uninstall the web app.

## 8. Changes to this Notice

8.1. We may update this Notice to reflect changes to our practices or the law. We will post the updated version with a new "Last updated" date and, where we introduce a new category of non-essential storage, request consent where required before using it.

## 9. Contact

Questions about this Notice may be sent to `privacy@getinkling.dev`. That address is pending activation. Until it is active, contact the inkling maintainers through GitHub Issues at `github.com/getinkling/inkling/issues`, or, for confidential matters, privately through GitHub Security Advisories at `github.com/getinkling/inkling/security/advisories/new`. Do not include personal information, copyright-protected material, or vulnerability details in a public GitHub issue.
