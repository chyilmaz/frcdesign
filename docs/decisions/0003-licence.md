# 0003: Licence and visibility

- Status: accepted
- Date: 2026-12-28
- Proposal: D-03

## Context

The existing application has no licence file, so its code could not be reused without permission. The licence also decides
which libraries can be linked and what other teams can do.

## Options

| Option | For | Against |
|---|---|---|
| Closed | Full control | No contributions from other teams |
| Apache-2.0 | Free use and contribution; patent clause; no right to name and logo | Others can make a closed product |
| GPL-3.0 | Distributed changes stay open | Some companies and projects avoid it |

## Decision

Apache-2.0. The repository stays private until the first public release. Making it public needs a separate approval.

The author of the existing application agreed to the use of its code in FRCDesign under Apache-2.0. The project owner
reported this on 2026-12-28. A written copy of the agreement is needed before the first public release.

## Consequences

- GPL and AGPL code is not linked into the application. LGPL code, such as Open CASCADE, stays replaceable.
- Ported data keeps its own licence and notice. The ReCalc data is MIT.
- Vendor CAD and vendor text are not covered by this licence and are not in the repository.
- Before the repository becomes public, its complete history is checked for secrets, vendor files and private data.
- A published version cannot be taken back from the people who received it.
- OpenAI's ChatGPT plan option for open-source applications can be examined in phase 7.

## Publication

On 2026-12-30 the owner asked for a public repository and a public release of 0.1.0. The check of the complete history found no
secrets, no vendor files and no code of the existing application ([provenance](../release/provenance.md)).
