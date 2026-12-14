# Patched crates

`accesskit_atspi_common` 0.21.2 from crates.io (MIT OR Apache-2.0, by the AccessKit authors), with one
change in `src/node.rs`: a node's heading level is passed on to AT-SPI as the `level` attribute, so
screen readers on Linux announce "heading level 2". Without it, Orca says only "heading". Remove this
patch once an AccessKit release does the same.
