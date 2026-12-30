# Security and Safety Policy

**In an emergency, if you see a new crack, or at any sign of danger, stop using this page and follow official instructions. If you are in danger or unsure whether you are safe, get to safety immediately. Do not wait for an alert.**

**Ante una emergencia, una grieta nueva o cualquier señal de peligro, deja de usar esta página y sigue las instrucciones de las autoridades. Si hay peligro o dudas de tu seguridad, ponte a resguardo de inmediato, sin esperar una alerta.**

**In an emergency, call: 131 ambulance, 132 fire brigade (Bomberos), 133 police (Carabineros).** Do not wait for an answer from this project.

**Ante una emergencia, llama: 131 ambulancia, 132 Bomberos, 133 Carabineros.** No esperes una respuesta de este proyecto.

## Supported versions

`suelovivo` is a static web page and a workspace of Rust crates with no backend
server, user accounts, or database. Security and safety fixes apply to `main`
and to the latest published static build.

## Reporting a software vulnerability

Please do **not** open a public issue for an exploitable software vulnerability
(such as cross-site scripting, unsafe binary or JSON parsing in Rust or
WebAssembly, service-worker cache poisoning, or supply-chain flaws in build
scripts).

Report it privately using GitHub's **Security → Report a vulnerability** form on
this repository:

- <https://github.com/pabloalvarez99/suelovivo/security/advisories/new>

It reaches the maintainers privately, and anyone they add to the report. No email addresses are used. Include:

1. Affected files or components (`crates/`, `web/`, `scripts/`).
2. Minimal input or steps that reproduce the issue.
3. Expected impact on a person opening the page or running the tools.

## Reporting dangerous, misleading, or outdated safety advice

Because `suelovivo` touches ground movement, landslides and whether a place is safe,
**wrong, ambiguous, or overconfident guidance on screen can harm people
directly** and is treated with the same priority as a security vulnerability:

- **Public warning (recommended when safe to share):** open an issue using the
  **Wrong or dangerous advice** template so visitors and contributors can see
  the warning right away.
- **Private report:** if you prefer to report privately first, submit it through
  **Security → Report a vulnerability** (<https://github.com/pabloalvarez99/suelovivo/security/advisories/new>).
  It reaches the maintainers privately, and anyone they add to the report.

Please include:

- The exact text, number, or screen shown by `suelovivo` (and in which language or
  viewport).
- How a person could misread or act on it to their harm.
- The official source that governs the topic (for Chile: SENAPRED at <https://senapred.cl/> or SERNAGEOMIN at <https://www.sernageomin.cl/>).
