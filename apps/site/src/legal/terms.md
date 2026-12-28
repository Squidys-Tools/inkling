# Terms of Service

**Last updated:** December 27, 2026
**Effective date:** December 28, 2026

## Key points

- These Terms govern Inkling Cloud, the optional hosted sync, web app, and shared-space service. The inkling desktop app, CLI, and browser extension are licensed separately under the MIT License, and these Terms do not restrict your rights under that license.
- Inkling Cloud is an invite-only beta. Features may change or be withdrawn, no fees are charged during the beta, and you must keep your own local backups.
- If you choose Zero-Knowledge End-to-End Encryption, we cannot recover your data or reset your keys. Losing all of your devices and your 24-word recovery key means permanent data loss.
- You are responsible for your content and for every shared link you create. We may disable links, suspend accounts, or remove access to content to respond to abuse, legal requirements, or security threats.

## 1. Agreement and scope

1.1. These Terms of Service ("**Terms**") form a binding agreement between you and the maintainers of the inkling open-source project (the "**inkling maintainers**", "**we**", "**us**", "**our**"). inkling is an independent open-source project operated by its maintainers. It is not a registered company or corporation. These Terms govern your access to and use of Inkling Cloud, which includes hosted sync across desktop devices, the web application at `app.getinkling.dev`, read-only shared spaces at `app.getinkling.dev/s/<slug>`, associated APIs, and related support (together, the "**Service**").

1.2. By creating an account, accepting an invitation, or using the Service, you agree to these Terms and acknowledge our [Privacy Policy](privacy.md). If you do not agree, do not use the Service.

1.3. If you use the Service on behalf of an organization, you represent that you have authority to bind that organization, and "you" refers to that organization as well as to you.

## 2. Definitions

- "**Software**" means the inkling desktop application, CLI, and browser extension published at `github.com/getinkling/inkling`.
- "**Your Content**" means all data you upload, sync, store, or share through the Service, including saved web pages, media, notes, highlights, tags, and assets, whether encrypted or not.
- "**Shared Space**" means a read-only collection made available at a URL of the form `app.getinkling.dev/s/<slug>#<key>`.
- "**Shared Link**" means the full URL of a Shared Space, including its fragment key.
- "**Managed Encryption**" and "**Zero-Knowledge E2EE**" have the meanings given in Section 7.
- "**Consumer**" means an individual using the Service for purposes outside their trade, business, craft, or profession.

## 3. Relationship between the Software license and these Terms

3.1. The Software is free, open-source software licensed under the MIT License. Your rights to use, copy, modify, and distribute the Software are governed solely by that license, and nothing in these Terms restricts them.

3.2. These Terms apply only to the Service. Using the Software without signing in to Inkling Cloud does not require you to accept these Terms.

3.3. The MIT License does not grant any right to access or use the Service, or any right to use our names, logos, or trademarks. Modified or third-party builds of the Software may connect to the Service only in compliance with these Terms, and we may block clients that degrade, abuse, or circumvent the Service's security or quota controls.

## 4. Eligibility

4.1. You must be at least 13 years old, or any higher minimum age required by local law to consent to the processing of personal data in your country (for example, 16 in certain EEA member states), to use the Service. If you are below the age of majority where you live, you may use the Service only with the involvement and consent of a parent or legal guardian, who agrees to these Terms on your behalf.

4.2. You may not use the Service if you are barred from receiving it under any applicable law, including sanctions laws (see Section 23), or if we have previously terminated your account for breach of these Terms.

4.3. During the beta, an account may be created only through a valid invitation. Invitations are personal, may not be sold or transferred, and may be revoked at any time before account creation.

## 5. Accounts and security

5.1. You must provide accurate account information and keep it current. You must keep your account email address active, as we use it for security, legal, and service notices.

5.2. You are responsible for safeguarding your password, passkeys, two-factor authentication factors, recovery key, and signed-in devices, and for all activity under your account. We strongly recommend enabling two-factor authentication or using passkeys.

5.3. You must notify us promptly if you suspect unauthorized access to your account. We are not liable for loss or damage arising from your failure to protect your credentials or devices, except to the extent caused by our breach of these Terms.

5.4. One person may hold only one account unless we agree otherwise. Accounts are personal and may not be shared, sold, or transferred.

## 6. Invite-only beta

6.1. **Beta status.** The Service is a pre-release beta. It may contain bugs, errors, and incomplete features, and may be unavailable, interrupted, or slower than intended.

6.2. **Changes.** We may add, change, limit, or remove features, change storage quotas or plan structures, reset beta-only features, or end the beta, at any time. We will give reasonable advance notice of changes that materially reduce the Service where practicable.

6.3. **Data durability.** We take reasonable measures to protect stored data, but we do not guarantee that data stored in the Service during the beta will be preserved. The Service is a sync service and is not a backup service. **You must maintain your own independent backups of your library**, for example through the Software's local library on at least one device and an independent copy of your local data folder.

6.4. **End of beta.** If we discontinue the Service entirely, we will give at least 30 days' notice, where practicable, so that you can export Your Content. If the beta ends and paid plans begin, Section 14.1 applies.

6.5. **Confidentiality.** Unless we have announced a feature publicly, information about unreleased features that we share with beta participants is confidential and may not be disclosed without our consent. This does not restrict you from discussing your own experience of publicly available features, or from exercising any right that cannot be waived by law.

## 7. Encryption modes and key responsibility

7.1. **Choice of mode.** When you set up the Service, you choose one of the following:

(a) **Managed Encryption.** Your Content is encrypted in transit with TLS and at rest with keys managed by the Service. Account recovery is available through standard methods (passkey, or password plus two-factor authentication, and email verification).
(b) **Zero-Knowledge E2EE.** Your Content is encrypted on your device before upload with keys we never hold. Access depends on your signed-in devices and your 24-word recovery key.

7.2. **No recovery under Zero-Knowledge E2EE.** YOU ACKNOWLEDGE AND AGREE THAT, UNDER ZERO-KNOWLEDGE E2EE:

(a) WE HAVE NO TECHNICAL ABILITY TO ACCESS, DECRYPT, RECOVER, OR RESET YOUR KEYS OR YOUR CONTENT;
(b) IF YOU LOSE ACCESS TO ALL OF YOUR SIGNED-IN DEVICES AND YOUR 24-WORD RECOVERY KEY, YOUR CONTENT WILL BE PERMANENTLY AND IRREVERSIBLY LOST;
(c) WE CANNOT ASSIST WITH RECOVERY IN ANY CIRCUMSTANCE, INCLUDING ON PROOF OF IDENTITY, COURT ORDER, OR PAYMENT; AND
(d) YOU ARE SOLELY RESPONSIBLE FOR RECORDING, STORING, AND PROTECTING YOUR RECOVERY KEY. Anyone who obtains your recovery key may be able to access your Content.

7.3. **No liability for key loss.** To the fullest extent permitted by law, we are not liable for any loss of access to, or loss of, Your Content resulting from the loss, destruction, disclosure, or compromise of your recovery key, passwords, passkeys, or devices.

7.4. **Changing modes.** Switching between encryption modes may require re-encryption of Your Content on your devices and may not be reversible without data migration. Follow the in-app instructions and keep a local backup before switching.

7.5. **Account access versus data access.** Under Zero-Knowledge E2EE we may still be able to restore access to your account (for example, your email and billing status) without being able to restore access to your encrypted Content.

## 8. Your Content

8.1. **Ownership.** As between you and us, you retain all rights you hold in Your Content. We claim no ownership of it.

8.2. **License to us.** You grant us a worldwide, non-exclusive, royalty-free license, for the duration of your use of the Service and the retention periods in our Privacy Policy, to host, store, copy, transmit, cache, encrypt, and display Your Content, and to create backups of it, solely as necessary to operate, secure, and provide the Service to you and to the recipients of Shared Links you create, and to comply with law. Under Zero-Knowledge E2EE, this license applies to the encrypted form of Your Content.

8.3. **Your responsibility.** You are solely responsible for Your Content and for your use of the Service. You represent and warrant that you have all rights necessary to store and share Your Content through the Service, and that Your Content and its use do not violate these Terms, any law, or the rights of any third party, including copyright, trademark, privacy, and publicity rights.

8.4. **Third-party web content.** The Software and the Service allow you to save copies of third-party web pages and media. Saving content does not give you any rights in it. You are responsible for ensuring that saving, storing, syncing, and sharing third-party content is permitted, whether by licence, by the content owner's terms, or by an applicable exception such as fair dealing or fair use.

8.5. **No monitoring obligation.** We do not pre-screen Your Content and have no obligation to monitor it. Under Zero-Knowledge E2EE, and for Shared Space content, we are technically unable to inspect it. We may act on reports, legal notices, and metadata as described in Sections 11 and 12.

## 9. Shared Spaces and Shared Links

9.1. **How links work.** A Shared Link contains a decryption key in its URL fragment (the portion after `#`). Standard browsers do not send the fragment to our servers. Anyone who obtains a Shared Link can view its content.

9.2. **Your sole responsibility.** You are solely responsible for:

(a) deciding with whom you share each Shared Link, and for any further distribution of it by recipients or others;
(b) revoking Shared Links you no longer want active;
(c) ensuring that all content in a Shared Space is lawful, non-infringing, and compliant with these Terms; and
(d) any consequences of sharing, including claims by third parties.

9.3. **Effect of revocation.** Revoking a Shared Link stops the Service from serving that Shared Space. It does not recall or delete copies that recipients have already viewed, downloaded, cached, or recorded.

9.4. **Not a public hosting service.** Shared Spaces are intended for sharing a library collection with people you choose. You may not use Shared Spaces as a public file host, content delivery network, media streaming service, software distribution channel, or embedded asset host, or to evade quotas or bandwidth limits.

9.5. **Our rights.** We may, without prior notice and without being able to see the content, rate-limit, disable, or remove any Shared Space or slug that is reported to us, that shows traffic patterns indicating misuse, or that we reasonably believe violates these Terms or the law, and may take action against the associated account under Section 12.

## 10. Acceptable use

10.1. You must not use the Service, or allow others to use it, to:

(a) upload, store, or share child sexual abuse material (CSAM), or any content that sexually exploits or endangers minors. We report apparent CSAM to the appropriate authorities and terminate associated accounts immediately;
(b) store or share content that is unlawful, including content that promotes terrorism or violent extremism, constitutes non-consensual intimate imagery, incites violence, or is defamatory, harassing, or threatening;
(c) infringe or misappropriate any copyright, trademark, trade secret, patent, privacy, publicity, or other right;
(d) upload, store, or distribute malware, viruses, ransomware, phishing pages, exploit kits, or other harmful code, or use the Service as command-and-control or exfiltration infrastructure;
(e) use Shared Spaces as described in Section 9.4 as prohibited;
(f) scrape, crawl, or harvest the Service or other users' data, or access the Service by automated means other than the Software or interfaces we document;
(g) probe, scan, or test the vulnerability of the Service, or breach or circumvent any authentication, encryption, rate-limiting, or quota measure, except through coordinated disclosure under our security policy and without accessing other users' data;
(h) interfere with, overload, or disrupt the Service, its infrastructure, or other users, including through denial-of-service attacks or excessive request volume;
(i) impersonate any person, misrepresent your affiliation, or create accounts by automated means or under false pretences;
(j) resell, sublicense, or provide the Service to third parties as a commercial hosting or storage offering without our written consent;
(k) send spam or unsolicited communications using Shared Links or any Service feature; or
(l) violate any applicable law, including export control and sanctions laws.

10.2. **Security research.** Good-faith security research conducted in accordance with our published security policy and reported through GitHub Security Advisories is welcome. Research must not access, modify, or destroy other users' data, degrade the Service, or involve social engineering or physical attacks.

## 11. Copyright and intellectual property complaints

11.1. **Policy.** We respect intellectual property rights and respond to notices of alleged infringement that comply with applicable law. Because Shared Space content and Zero-Knowledge E2EE content are encrypted, we act on the slug, URL, or account identified in a notice, and generally cannot review the content itself.

11.2. **United States (DMCA).** To submit a notice under 17 U.S.C. § 512(c), send the inkling maintainers, as our designated agent, at `legal@getinkling.dev` (or, until that address is active, through the interim channels in Section 28) a written communication that includes:

(a) a physical or electronic signature of the copyright owner or a person authorized to act on their behalf;
(b) identification of the copyrighted work claimed to be infringed;
(c) identification of the infringing material, including the full Shared Space URL or slug, sufficient for us to locate it;
(d) your name, address, telephone number, and email address;
(e) a statement that you have a good-faith belief that the use is not authorized by the copyright owner, its agent, or the law; and
(f) a statement, made under penalty of perjury, that the information in the notice is accurate and that you are authorized to act on behalf of the copyright owner.

11.3. **Counter-notice.** If your material was removed or disabled following a DMCA notice and you believe this was a mistake or misidentification, you may send our designated agent a counter-notice that includes: your physical or electronic signature; identification of the material and the location where it appeared before removal; a statement under penalty of perjury that you have a good-faith belief that the material was removed or disabled as a result of mistake or misidentification; your name, address, and telephone number; and a statement that you consent to the jurisdiction of the U.S. federal district court for the judicial district in which your address is located (or, if your address is outside the United States, any judicial district in which we may be found), and that you will accept service of process from the person who submitted the original notice or their agent. Unless the complainant notifies us that it has filed a court action, we may restore the material 10 to 14 business days after receiving a valid counter-notice.

11.4. **Canada (Notice-and-Notice).** We comply with sections 41.25 to 41.27 of the *Copyright Act* (Canada). A notice of claimed infringement must be in writing and state: the claimant's name and address; the work or other subject matter to which the claimed infringement relates; the claimant's interest or right in that work; the location data (such as the Shared Space URL or slug) associated with the claimed infringement; the infringement claimed; and the date and time of the claimed infringement. On receipt of a compliant notice, we will forward it electronically to the account holder associated with the location data, inform the claimant that it has been forwarded (or why it could not be), and retain records as the Act requires. Forwarding a notice does not imply that we have formed a view on its merits. Notices must not include settlement demands or requests for personal information, as prohibited by the Act. Independently of the Notice-and-Notice regime, we may disable or remove material in accordance with these Terms.

11.5. **Other jurisdictions and other IP rights.** Notices concerning trademarks, other rights, or other jurisdictions (including notices under the EU Digital Services Act) may be sent to `legal@getinkling.dev` and should identify the right claimed, the location of the material, and the basis of the complaint.

11.6. **Repeat infringers.** We will, in appropriate circumstances, disable Shared Spaces of and terminate the accounts of users who are the subject of repeated valid infringement notices or who we determine to be repeat infringers.

11.7. **Misrepresentation.** Knowingly submitting a false or misleading notice or counter-notice may expose you to liability for damages, including costs and legal fees, under 17 U.S.C. § 512(f) and other applicable law.

## 12. Enforcement, suspension, and termination by us

12.1. **Our rights.** We may, at our discretion and with or without notice, take any of the following actions where we reasonably believe it is necessary to address a breach of these Terms, to comply with law or a valid legal order, to respond to a credible report, to prevent harm to users, third parties, or the Service, or to address a security threat:

(a) disable, rate-limit, or remove any Shared Space or slug;
(b) restrict features, uploads, or sync;
(c) suspend your account temporarily; or
(d) terminate your account permanently.

12.2. **Immediate action.** We may act immediately and without prior notice in cases involving CSAM, malware, active security threats, legal orders, or serious harm. Otherwise, where practicable and lawful, we will notify you of the action, the reason for it, and how to respond or appeal.

12.3. **Appeals.** You may contest an enforcement action by replying to our notice or by writing to `legal@getinkling.dev` within 30 days. We will review appeals in good faith and inform you of the outcome.

12.4. **Data after termination by us.** If we terminate your account for reasons other than illegal content, a legal order, or a security threat, we will, where practicable and lawful, give you at least 30 days to export Your Content before deletion. We are not obligated to provide export access where termination results from illegal content, a legal order, or a serious security threat.

## 13. Storage regions

13.1. You select a storage region for Your Content at signup. Currently only **Americas** is available. Europe and Asia are not available yet and may be added based on demand, at our discretion. We do not commit to any date for new regions.

13.2. Changing your region after signup, if we offer it, may require a migration that temporarily limits access to the Service. Region selection governs where encrypted Library Data is stored. Other data, such as delivery logs and account communications, may be processed in other locations as described in our Privacy Policy and Subprocessors Notice.

## 14. Plans, fees, quotas, and billing

14.1. **No fees during the beta.** No fees are charged during the invite-only beta, and no payment information is collected. Before billing begins we will give beta participants at least 30 days' notice of the applicable plans, prices, and terms. **You will not be charged unless you affirmatively subscribe to a paid plan.** If you do not subscribe, your account may revert to a free or limited tier or be closed, with a reasonable period to export Your Content.

14.2. **Planned pricing.** Our planned Inkling Cloud pricing is USD $4 per month or USD $39 per year, including 15 GB of encrypted storage. Planned prices are indicative and are not an offer. The prices, quotas, and features that apply to you are those shown at checkout when you subscribe. Inkling Team is not currently available.

14.3. **Beta Founder rate.** We plan to offer eligible beta participants a Beta Founder rate of USD $3 per month or USD $29 per year (the "**Founder Rate**"), on the following conditions:

(a) **Eligibility.** The Founder Rate is available only to accounts that participated in the beta and subscribe to a paid plan within the eligibility window we announce.
(b) **Lock.** The Founder Rate applies for as long as the subscription remains continuously active on the same plan and billing interval, and is not affected by later increases to our standard prices.
(c) **Forfeiture.** The Founder Rate is permanently forfeited, and cannot be reinstated, if: (i) you cancel the subscription, and it lapses at the end of the paid period; (ii) a payment fails and remains unpaid at the end of any grace period we provide; (iii) you change to a different plan, tier, or billing interval; or (iv) we terminate your account for breach of these Terms. After forfeiture, any new subscription is charged at the then-current standard price.
(d) **Taxes.** The Founder Rate excludes applicable taxes, which are charged in addition.
(e) **Non-transferable.** The Founder Rate is personal to the account, is not transferable, and has no cash value.
(f) **Plan changes by us.** If we discontinue the plan to which the Founder Rate applies, we will offer a comparable plan at the Founder Rate or at a price no less favourable to you, or allow you to cancel with a prorated refund of any prepaid fees.

14.4. **Billing and renewal.** Paid subscriptions are billed in advance, monthly or annually, and **renew automatically** for successive periods of the same length at the price then applicable to your subscription, until cancelled. You authorize us and our payment processor to charge your payment method for each renewal. For annual subscriptions, we will send a reminder before renewal where required by law.

14.5. **Taxes.** Prices are stated exclusive of taxes unless otherwise indicated. You are responsible for all applicable sales, use, value-added, goods and services, harmonized, and similar taxes and levies, which we will collect where required.

14.6. **Price changes.** We may change standard prices with at least 30 days' notice before the change takes effect. Changes take effect at the start of your next billing period. If you do not agree to a change, you may cancel before it takes effect. Price changes do not apply to a locked Founder Rate under Section 14.3(b), apart from taxes.

14.7. **Cancellation and refunds.** You may cancel at any time in your account settings. Cancellation takes effect at the end of the current paid period, and you retain access until then. Except where required by law or stated in these Terms, fees are non-refundable and we do not provide prorated refunds for partial periods. Nothing in this Section limits any statutory right of withdrawal or refund, including the rights of Consumers in the EU and UK to withdraw from a distance contract within 14 days, and any other statutory consumer rights in your place of residence.

14.8. **Storage quotas.** Each plan includes a storage quota, measured on the encrypted size of Your Content as stored. If your account exceeds its quota:

(a) we will notify you;
(b) we may pause the upload and sync of new or changed content until usage is back within the quota or you move to a plan with a larger quota;
(c) your existing content remains accessible and exportable; and
(d) we will not delete Your Content solely because the account is over quota without first giving at least 30 days' notice.

14.9. **Non-payment.** If a payment fails, we may retry the charge and provide a grace period. If payment is not received by the end of the grace period, we may downgrade or suspend the paid features of your account. Section 14.8 applies to any resulting over-quota condition.

## 15. Service availability and support

15.1. We do not commit to any service level, uptime, or response time during the beta. We may perform maintenance that interrupts the Service, with notice where practicable.

15.2. Support is provided on a reasonable-efforts basis through the channels we publish.

## 16. Third-party services and content

16.1. The Service and the Software may display or link to third-party websites, embedded media, and services that we do not control. We are not responsible for their content, availability, security, or practices, and your use of them is governed by their terms.

## 17. Feedback

17.1. If you send us suggestions, ideas, or other feedback, you grant us a perpetual, irrevocable, worldwide, royalty-free license to use it for any purpose without obligation to you. Feedback contributed to the Software repository is governed by the contribution terms in the repository.

## 18. Our intellectual property

18.1. Apart from the Software, which is licensed under the MIT License, the Service, including its non-public server software, designs, and documentation, is owned by us or our licensors and protected by intellectual property laws. We grant you a limited, revocable, non-exclusive, non-transferable right to access and use the Service in accordance with these Terms.

18.2. "inkling", "Inkling Cloud", and the inkling logos are trademarks of the inkling project. These Terms grant no right to use them except as permitted by law or by our published trademark guidelines.

## 19. Termination by you and effect of termination

19.1. You may stop using the Service and delete your account at any time in your account settings. Deleting your account cancels any subscription in accordance with Section 14.7.

19.2. On termination for any reason: your right to use the Service ends; all Shared Links you created stop working; and Your Content is deleted in accordance with our Privacy Policy, subject to Section 12.4 and any legal hold. Deletion is permanent. Your local library in the Software is not affected.

19.3. Sections 7.2, 7.3, 8.3, 8.4, 9.2, 9.3, 11.7, and 17 to 27, and any accrued payment obligations, survive termination.

## 20. Disclaimers

20.1. TO THE FULLEST EXTENT PERMITTED BY LAW, THE SERVICE IS PROVIDED "AS IS" AND "AS AVAILABLE", WITH ALL FAULTS AND WITHOUT WARRANTIES OF ANY KIND, WHETHER EXPRESS, IMPLIED, OR STATUTORY, INCLUDING ANY WARRANTIES OF MERCHANTABILITY, MERCHANTABLE QUALITY, FITNESS FOR A PARTICULAR PURPOSE, TITLE, NON-INFRINGEMENT, ACCURACY, AND QUIET ENJOYMENT, AND ANY WARRANTIES ARISING FROM COURSE OF DEALING OR USAGE OF TRADE.

20.2. WITHOUT LIMITING SECTION 20.1, WE DO NOT WARRANT THAT THE SERVICE WILL BE UNINTERRUPTED, TIMELY, SECURE, OR ERROR-FREE; THAT DATA WILL BE PRESERVED, SYNCED ACCURATELY, OR NOT LOST OR CORRUPTED; THAT ANY ENCRYPTION WILL BE FREE OF VULNERABILITIES; OR THAT DEFECTS WILL BE CORRECTED.

20.3. YOU ARE RESPONSIBLE FOR MAINTAINING INDEPENDENT BACKUPS OF YOUR CONTENT.

20.4. Some jurisdictions do not allow the exclusion of certain warranties. In those jurisdictions, the above exclusions apply only to the extent permitted by law, and any legal guarantees that cannot be excluded continue to apply.

## 21. Limitation of liability

21.1. TO THE FULLEST EXTENT PERMITTED BY LAW, NEITHER WE NOR ANY INKLING MAINTAINER, CONTRIBUTOR, CONTRACTOR, OR LICENSOR WILL BE LIABLE FOR ANY INDIRECT, INCIDENTAL, SPECIAL, CONSEQUENTIAL, EXEMPLARY, OR PUNITIVE DAMAGES, OR FOR ANY LOSS OF PROFITS, REVENUE, GOODWILL, BUSINESS OPPORTUNITY, OR DATA, OR LOSS OR CORRUPTION OF CONTENT, OR COSTS OF SUBSTITUTE SERVICES, ARISING OUT OF OR RELATING TO THESE TERMS OR THE SERVICE, WHETHER IN CONTRACT, EXTRA-CONTRACTUAL LIABILITY, TORT (INCLUDING NEGLIGENCE), STRICT LIABILITY, OR ANY OTHER THEORY, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGES.

21.2. TO THE FULLEST EXTENT PERMITTED BY LAW, THE TOTAL AGGREGATE LIABILITY OF THE INKLING MAINTAINERS, COLLECTIVELY, ARISING OUT OF OR RELATING TO THESE TERMS OR THE SERVICE WILL NOT EXCEED THE GREATER OF (A) USD $50 AND (B) THE TOTAL FEES YOU PAID US FOR THE SERVICE IN THE 12 MONTHS BEFORE THE EVENT GIVING RISE TO THE CLAIM.

21.3. THE LIMITATIONS IN THIS SECTION APPLY EVEN IF A LIMITED REMEDY FAILS OF ITS ESSENTIAL PURPOSE, AND REFLECT AN ALLOCATION OF RISK THAT IS AN ESSENTIAL BASIS OF THE BARGAIN BETWEEN YOU AND US, INCLUDING THE PROVISION OF THE SERVICE FREE OF CHARGE DURING THE BETA.

21.4. Nothing in these Terms excludes or limits liability for death or personal injury caused by negligence, for fraud or fraudulent misrepresentation, for intentional or gross fault, or for any other liability that cannot be excluded or limited under applicable law.

## 22. Indemnification

22.1. To the fullest extent permitted by law, you will defend, indemnify, and hold harmless the inkling maintainers and inkling's contributors, contractors, and licensors from and against all claims, demands, proceedings, losses, damages, liabilities, fines, costs, and expenses (including reasonable legal fees) arising out of or relating to: (a) Your Content; (b) any Shared Link you create or distribute, and any use of it by any person; (c) your breach of these Terms or of any law; or (d) your infringement or violation of any third-party right.

22.2. We will notify you of any claim for which we seek indemnification, and may assume control of the defence at our own cost, in which case you will cooperate as reasonably requested. You may not settle any claim that imposes obligations on us without our prior written consent.

22.3. This Section does not apply to Consumers to the extent such obligations are prohibited or unenforceable under applicable consumer protection law.

## 23. Export controls and sanctions

23.1. The Service and the Software include encryption technology and may be subject to export control and sanctions laws, including the *Export and Import Permits Act* (Canada), the *Special Economic Measures Act* (Canada), the U.S. Export Administration Regulations, and sanctions administered by the U.S. Office of Foreign Assets Control. You represent that you are not located in, organized under the laws of, or ordinarily resident in any country or region subject to comprehensive sanctions, and that you are not listed on any applicable restricted-party list. You will not use, export, or re-export the Service in violation of these laws.

## 24. Governing law and jurisdiction

24.1. These Terms are governed by the law that applies under the conflict-of-laws rules of the court hearing the dispute. The United Nations Convention on Contracts for the International Sale of Goods does not apply.

24.2. Before starting formal proceedings, you and we agree to try in good faith to resolve any dispute informally by contacting the other party and allowing at least 30 days for a response. This does not prevent either party from seeking urgent injunctive relief or from exercising any right that cannot be waived.

24.3. Any dispute that is not resolved informally may be brought before a court of competent jurisdiction.

24.4. **Mandatory rights always apply.** Nothing in these Terms deprives you of the protection of the mandatory consumer protection and data protection laws of your place of residence, or of any right to bring proceedings in the courts of your place of residence or before a data protection authority where that right cannot be waived.

## 25. Regional terms

25.1. **Consumers generally.** If you are a Consumer, any provision of these Terms that is inconsistent with the mandatory consumer protection law of your place of residence does not apply to you to the extent of that inconsistency. No provision of these Terms requires arbitration.

25.2. **EU and UK Consumers.** If you are a Consumer resident in the EU or UK, you benefit from the mandatory provisions of the law of your country of residence, and you may bring proceedings in the courts of that country. You have the legal guarantees of conformity for digital services provided by your national law, and nothing in these Terms limits them. The European Commission's online dispute resolution platform is no longer available.

25.3. **California residents.** Under California Civil Code § 1789.3, California users may contact the Complaint Assistance Unit of the Division of Consumer Services of the California Department of Consumer Affairs in writing at 1625 North Market Blvd., Suite N 112, Sacramento, CA 95834, or by telephone at (800) 952-5210.

## 26. Changes to these Terms

26.1. We may modify these Terms. For material changes, we will notify you by email or in-app notice at least 30 days before the changes take effect, unless a change is required sooner by law or to address a security threat or abuse, in which case we will give as much notice as is practicable. If you do not agree to the changes, you may stop using the Service and delete your account before they take effect, and if you have prepaid fees for a period extending beyond the effective date, request a prorated refund for the unused portion. Continued use after the effective date constitutes acceptance, except where applicable law requires your express consent, in which case we will request it.

## 27. General

27.1. **Entire agreement.** These Terms, together with the Privacy Policy and any policies expressly incorporated by reference, are the entire agreement between you and us regarding the Service and supersede all prior agreements and understandings on that subject.

27.2. **Severability.** If any provision is held invalid, illegal, or unenforceable, it will be enforced to the maximum extent permitted and the remaining provisions remain in full force.

27.3. **Assignment.** You may not assign or transfer these Terms without our prior written consent. We may assign these Terms to a successor maintainer, foundation, or legal entity formed to operate inkling or the Service, with notice to you.

27.4. **Force majeure.** We are not liable for any delay or failure to perform caused by events beyond our reasonable control, including acts of God, natural disasters, epidemics, war, terrorism, civil unrest, labour disputes, government action, failures of utilities, telecommunications, or third-party hosting or network providers, and denial-of-service or other cyberattacks.

27.5. **No waiver.** Our failure to enforce any provision is not a waiver of our right to do so later.

27.6. **Notices.** We may send notices to the email address associated with your account or by in-app notice. Notices to us must be sent to `legal@getinkling.dev` or, until that address is active, through the interim channels in Section 28.

27.7. **Relationship.** Nothing in these Terms creates a partnership, joint venture, employment, or agency relationship.

27.8. **No third-party beneficiaries.** These Terms confer no rights on any third party, except as expressly stated in Sections 21 and 22.

27.9. **Interpretation.** Headings are for convenience only. "Including" means "including without limitation".

27.10. **Language.** These Terms are written in English. Any translation is provided for convenience only, and the English version prevails in the event of any inconsistency, to the extent permitted by law.

## 28. Contact

| Purpose | Contact | Status |
| --- | --- | --- |
| Legal notices, copyright notices (DMCA agent and Notice-and-Notice), appeals | `legal@getinkling.dev` | Pending activation |
| Privacy | `privacy@getinkling.dev` | Pending activation |
| Security vulnerabilities | GitHub Security Advisories: `github.com/getinkling/inkling/security/advisories/new` | Active |
| Security (email) | `security@getinkling.dev` | Pending activation |
| Interim contact for all matters | GitHub Issues: `github.com/getinkling/inkling/issues` | Active |

The email addresses above are pending activation. Until they are active, contact the inkling maintainers through GitHub Issues at `github.com/getinkling/inkling/issues`, or, for confidential matters, privately through GitHub Security Advisories at `github.com/getinkling/inkling/security/advisories/new`. Do not include personal information, copyright-protected material, or vulnerability details in a public GitHub issue.
