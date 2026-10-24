# QuietKey · 静钥: visual language

A small, quiet place for a digital life. The original interface uses warm paper, muted evergreen, restrained brass focus outlines and a book-like serif heading treatment, all with local system fonts. It does not reproduce KeePass's window layout or visual assets.

The `q` mark combines a key-like descender with a soft asymmetric enclosure. The welcome panel's intersecting line orbits and offset solid shape are CSS geometry, not downloaded artwork. A persistent left navigation separates everyday entries from tools and settings. Collection rows use letter tiles rather than fetching site favicons, preventing incidental network disclosure. Details have a deliberate reading order: identity, username, protected password, website, notes, metadata, actions.

Wide layouts use two-column collection/detail and paired utility cards. At intermediate widths the detail stacks beneath the collection. On narrow screens the navigation becomes an explicit focus-managed drawer. Forms collapse to one column; generated secrets and long notes wrap. Motion is limited to subtle button/drawer transitions, with a reduced-motion override.

Light, dark and follow-system themes are settings stored only through the encrypted native vault. Focus states remain visible; state is never communicated by color alone. Critical actions explain what will be changed, what remains recoverable, and whether external backups still need an old password.

This document describes implementation intent, not a visual sign-off. Browser rendering was blocked before launch in the recovery environment; see UI-QA.md.
