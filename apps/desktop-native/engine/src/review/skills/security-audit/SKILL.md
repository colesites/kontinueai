---
name: security-audit
description: Exploitable vulnerabilities, exposed data and missing authorization.
---

# Security audit

Find vulnerabilities an attacker could use because of this change.

## Checklist

### Authentication
- Sessions and tokens verified, including expiry, issuer and audience
- Ways around a sign-in check: another route, method or default

### Authorization
- Permission checked on the server, not only in the interface
- Ownership checked for every id that comes from the client
- Admin and internal functions callable from outside

### Untrusted input
- SQL, shell, template and HTML injection
- Server-side requests to an address the user picks (SSRF), including redirects and private networks
- Path traversal, and links that lead out of a folder
- Unsafe deserialization

### Data
- Secrets in code, logs, error messages or client bundles
- Personal data sent or returned that isn't needed
- Weak or home-made cryptography, predictable tokens

### Exposure
- Limits on endpoints that cost money or send messages
- Webhooks without a signature check or replay protection

## Method

1. Mark where untrusted data enters the changed code.
2. Follow it to where it does something, noting every check on the way.
3. Read the authentication and ownership helpers; don't trust their names.
4. Write the attack as steps. If a step needs access the attacker lacks, drop it.

## Findings

- "why" is the attack: who, with what request, gets what.
- No hypothetical weaknesses without a credible path.
