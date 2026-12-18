# Changelog

## Unreleased

## 0.2.6

- Changes since 0.2.5.

## 0.2.5

- Changes since 0.2.4.

## 0.2.4

- Changes since 0.2.3.

## 0.2.3

- The manifest declares KHP 202612. The document format is unchanged.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.
- A `.kvector` is kition-sdk's Kition document file (`application/vnd.kition.vector+zip`): a ZIP of
  `mimetype`, `meta.json` and `content.json`, the drawing's replica content, read and written by
  `kition-container`. It holds no bytes: images, previews, placed documents' files and embedded ICC
  profiles are asset references the host keeps; a package carries their bytes under
  `assets/<sha256>`, and the files the engine writes itself are packages. Files of the earlier JSON
  layout are not read. The native save options Create PDF-Compatible File (`pdfCompatible`) and
  `compress`, and the Use Compression preference, are gone (the `.ai` options of those names stay).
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
