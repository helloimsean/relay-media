# Security

Please [report security issues privately](https://github.com/helloimsean/relay-media/security/advisories/new). Include the affected commit, operating system, tool versions, expected behavior and a minimal example using non-sensitive media. Remove signed links, tokens and private file paths from logs. Please keep security reports out of public issues.

## Trust boundaries

- Relay starts external programs as your user. Keep the application directory and PATH under your control. A tool next to the app takes priority over PATH.
- Pasting a valid URL starts a network lookup before you click Download. Only use trusted URLs. The downloader can follow redirects and contact other hosts. Media processing is not sandboxed.
- Local conversions and thumbnail decoding restrict FFmpeg input protocols to files. Only open media from sources you trust.
- Settings, queued work and recent results are local plaintext JSON. Pending work can include full URLs and query strings. Protect the configuration directory and never share jobs.json.
- Keep yt-dlp and FFmpeg current. The RustSec workflow checks Cargo.lock. It does not cover external programs or every possible defect in application code.
- By default Windows release builds contact GitHub on launch. Automatic updates trust the release publisher and GitHub's HTTPS API for the expected digest. This detects mismatched downloads but does not protect against compromise of the publishing account. Keep the app directory writable only by trusted users.

Security fixes target the latest main branch.
