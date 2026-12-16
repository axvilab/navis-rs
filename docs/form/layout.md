---
title: The layout of a form
summary: Arrange a Navis form in sections, tabs or steps, and open it on a page, in a dialog or in a drawer.
order: 1
---

# The layout of a form

A form draws the fields you name, in two columns. A part such as a section starts at the field named next and goes on to
the next part.

## Sections

```rust
.section("Shipment")
.description("What is sent, and who sends it.")
.field(Shipment::number)
.field(Shipment::supplier)
.field(Shipment::status)
.field(Shipment::port)
.section("Cargo")
.columns(Columns::Three)
.field(Shipment::crates)
// …
.section("More")
.collapsed()
.field(Shipment::notes)
```

![A form in three sections, the last one folded](images/sections-light.png)

`.columns(..)` sets how many fields stand side by side. `.collapsible()` lets a section be folded, and
`.collapsed()` starts it folded. On a phone there is one column.

## Tabs

```rust
.tab("General")
.icon(Icon::FileText)
.field(Shipment::number)
// …
.tab("Cargo")
.icon(Icon::Boxes)
.field(Shipment::crates)
```

![A form with the tabs General and Cargo](images/tabs-light.png)

An error in a tab that isn't open is counted on it, and the form opens on the first one that has an error.

## Steps

Steps lead through a long form one part at a time:

```rust
fn form(form: Form<Shipment>) -> Form<Shipment, impl Complete> {
    form.step("Shipment")
        .description("What is sent, and who sends it.")
        .field(Shipment::number)
        // …
        .step("Cargo")
        .field(Shipment::crates)
```

![The first of two steps, with the button Next](images/steps-light.png)

"Next" checks the fields so far and saves nothing. A record that exists shows its steps as tabs, so any part can
be changed at once.

With tabs or steps the function returns `Form<Shipment, impl Complete>`, as here. The compiler asks for it when it is
missing.

## In a dialog or a drawer

A form opens on a page of its own unless it says otherwise:

```rust
form.create_in(Place::Modal)
    .edit_in(Place::Drawer)
    .window(Window::new().icon(Icon::Container).width(Width::Wide))
```

![The form in a drawer at the side of the list](images/drawer-light.png)

Leaving a form with changes that aren't saved asks first.

[Forms in detail](../forms.md) has the settings that are left.
