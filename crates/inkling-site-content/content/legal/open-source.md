# Open Source License & Bill of Materials Notice

**Last updated:** December 27, 2026

## Key points

- The inkling desktop app, CLI, and browser extension are free, open-source software licensed under the MIT License. Source code is published at `github.com/getinkling/inkling`.
- The MIT License covers the published source code. It does not grant rights to use Inkling Cloud, to use the inkling names and logos, or to use content you save with the software.
- The software includes third-party open-source components, each distributed under its own license. Those licenses and notices are listed in Section 5.
- The software is provided "as is", without warranty of any kind, as stated in the MIT License.

## 1. Scope

1.1. This Notice is provided by the maintainers of the inkling open-source project (the "**inkling maintainers**", "**we**", "**us**", "**our**"). inkling is an independent open-source project operated by its maintainers. It is not a registered company or corporation. This Notice applies to the inkling desktop application for Windows, macOS, and Linux, the inkling command-line interface (CLI), and the inkling browser extension (together, the "**Software**"), together with the third-party components distributed with them.

1.2. The Inkling Cloud hosted service is not covered by this Notice. Inkling Cloud is governed by the [Terms of Service](terms.md).

## 2. The inkling license

2.1. The Software is licensed under the MIT License. The authoritative copy of the license, including its copyright notice, is the `LICENSE` file in the root of the repository at `github.com/getinkling/inkling`. If the text below differs from that file for any release, the `LICENSE` file distributed with that release governs.

2.2. The license terms are as follows:

> MIT License
>
> Copyright (c) 2026 exodus712 and the inkling contributors
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## 3. What the license covers and does not cover

3.1. **Covered.** The MIT License applies to the source code, build scripts, and documentation published in the inkling repository, except files that carry a different license notice or that are third-party components listed in Section 5.

3.2. **Not covered.** The MIT License does not grant:

(a) any right to access or use Inkling Cloud, its servers, or its APIs, which are governed by the Terms of Service;
(b) any right to use the names "inkling" or "Inkling Cloud", our logos, or other trademarks (see Section 7);
(c) any right in third-party components beyond the rights granted by their own licenses;
(d) any right in content you save using the Software, including third-party web pages and media, which remains subject to the rights of its owners; or
(e) any right in photographs, illustrations, or artwork used on our Websites, which are credited in Section 13 and licensed under their own terms.

## 4. Privacy characteristics of the Software

4.1. The Software stores your library locally in a SQLite database and assets folder, contains no telemetry, and requires no account. It makes network connections only when you save a URL, play a third-party embed, check `dl.getinkling.dev` for updates (with no user or device tracking identifiers), or sign in to Inkling Cloud. The browser extension communicates only with the desktop app over `127.0.0.1`. See the [Privacy Policy](privacy.md) for details.

4.2. Modified builds and forks distributed by third parties are not reviewed by us and may behave differently. We are not responsible for them.

## 5. Third-party components and bill of materials

5.1. The Software incorporates third-party open-source components, each licensed under its own terms by its respective copyright holders. Your use of each component is subject to its license. Nothing in this Notice or in the MIT License above modifies any third-party license.

5.2. **Component inventory.** For each release, the inventory below lists every third-party component distributed in the Software's binaries and packages, with its version, license (as an SPDX identifier), and source location. The required copyright and license notices for these components are reproduced in full in the license notices file distributed with that release.

5.3. **Machine-readable bill of materials.** A software bill of materials in a standard format (SPDX or CycloneDX) for each release is available inside the desktop application (Settings, Open Source Licenses) and in the live component inventory generated at build time below.

5.4. **Accuracy.** We prepare the inventory from the dependency manifests used to build each release. If you believe a component or notice is missing or incorrect, please report it through the public repository's issue tracker or to `legal@getinkling.dev`, and we will correct it promptly.

## 6. Source code for copyleft components

6.1. If any release includes a component licensed under terms that require source code to be made available, such as the GNU Lesser General Public License or the Mozilla Public License, the corresponding source code for that component is available from the source location listed in Section 5.2. Where a license requires a written offer, we offer, for at least three years after we last distribute the relevant release, to provide the complete corresponding source code for that component on request to `legal@getinkling.dev`, for no more than the cost of physically performing the distribution.

6.2. Where a license permits you to modify and relink a library, nothing in our distribution terms prohibits you from doing so or from reverse engineering for the purpose of debugging such modifications.

## 7. Trademarks

7.1. "inkling", "Inkling Cloud", and associated logos are trademarks of the inkling project. The MIT License does not grant permission to use them.

7.2. You may use the name "inkling" in a factual way to refer to the Software, for example to state that your project is a fork of or is compatible with inkling. You may not distribute modified versions of the Software under the inkling name or logos, or in a way that suggests that they are official releases or endorsed by us, without our written permission. Forks should use a different name and icon.

## 8. Contributions

8.1. Unless a separate written agreement or contributor license agreement states otherwise, any contribution you intentionally submit for inclusion in the Software is licensed under the MIT License, and you represent that you have the right to submit it under that license. Contributions are subject to the contribution guidelines and code of conduct published in the repository.

## 9. Third-party content and services

9.1. The Software can retrieve and display third-party web pages and play embedded media from third-party platforms such as YouTube, Vimeo, and X. That content and those services are not part of the Software, are not licensed under the MIT License, and are subject to the terms and policies of their owners. You are responsible for your use of them.

## 10. No warranty and limitation of liability

10.1. As stated in the MIT License, the Software is provided "as is", without warranty of any kind. To the fullest extent permitted by law, the authors, copyright holders, inkling maintainers, and contributors are not liable for any claim, damages, or other liability arising from the Software or its use, including data loss. You are responsible for backing up the local library stored by the Software.

10.2. Where applicable law does not allow these exclusions, they apply to the extent permitted.

## 11. Official distribution channels and integrity

11.1. Official releases are distributed only through `dl.getinkling.dev` and the releases page of `github.com/getinkling/inkling`, and through any browser extension stores or package managers we list in the repository. Where we publish checksums or code signatures, verify them before installation. Builds obtained from other sources are not official, and we accept no responsibility for them.

## 12. Export controls

12.1. The Software includes cryptographic functionality. Its export, re-export, or import may be subject to the laws of Canada, the United States, and other countries, including the *Export and Import Permits Act* (Canada) and the U.S. Export Administration Regulations. You are responsible for complying with those laws.

## 13. Photo and artwork credits

13.1. Photographs, illustrations, and artwork used on our Websites and in promotional materials are the property of their respective creators and are used under the licenses indicated below. They are not licensed under the MIT License.

<!-- Credits are appended programmatically from the site's credit data. -->

## 14. Contact

| Purpose | Contact | Status |
| --- | --- | --- |
| Licensing, notices, and source code requests | `legal@getinkling.dev` | Pending activation |
| Security vulnerabilities | GitHub Security Advisories: `github.com/getinkling/inkling/security/advisories/new` | Active |
| Security (email) | `security@getinkling.dev` | Pending activation |
| Interim contact for all matters | GitHub Issues: `github.com/getinkling/inkling/issues` | Active |

The email addresses above are pending activation. Until they are active, contact the inkling maintainers through GitHub Issues at `github.com/getinkling/inkling/issues`, or, for confidential matters, privately through GitHub Security Advisories at `github.com/getinkling/inkling/security/advisories/new`. Do not include personal information, copyright-protected material, or vulnerability details in a public GitHub issue.
