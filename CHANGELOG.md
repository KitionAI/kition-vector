# Changelog

## Unreleased

- A drawing stores its values in the form every kit uses (KitModel M28, M29): lower camelCase
  member names, marks and words, `kind` on every value of several shapes (node data, paints,
  live shapes, envelopes, repeats, tilings, text layouts, area fits, blend spacing, layer colours,
  dataset values, brushes), no `null`; File Info dates are ISO 8601 UTC, a layer's Dim Images, a
  pattern's Dim Copies and a graph's column and cluster widths are stored as fractions. The JSON
  commands take and answer for these values (paints, arrowheads, text styles' attributes, brush
  options, `file.node`, `file.json`, plug-in paints) is the same. `docs/architecture.md`, "Stored
  values", lists the units.

## 0.1.0

First public version.
