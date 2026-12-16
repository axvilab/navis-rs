---
title: Files and pictures
summary: One file or several in a Navis form, where they are stored and what happens to them when the record changes.
order: 6
---

# Files and pictures

The model's column holds a file's path, and the input struct holds the upload itself:

```rust
pub photo: Option<String>,
```

```rust
#[fill(skip)]
#[validate(image, max_kilobytes(4096))]
pub photo: Option<UploadedFile>,
```

`#[fill(skip)]` is there because the panel stores the file and writes its path. The resource names the
field in `files(..)`:

```rust
#[navis::resource(input = StoreKit, files(photo, gallery), relations(supplier))]
```

In the form it is named through the input struct, which derives `navis::Fields` for that:

```rust
.field(StoreKit::photo)
.accept(FileKind::Image)
.directory("kits")
```

![An empty file field: drop a file here or choose one](images/file-empty-light.png)

Once there is a file, the field shows it, with a way to open and to remove it:

![A stored picture with its name, Open and Remove](images/file-light.png)

## Several files

A `Vec` of uploads, whose column is JSON:

```rust
pub gallery: Option<Json<Vec<String>>>,
```

```rust
#[fill(skip)]
#[validate(max_items(8), each(image, max_kilobytes(4096)))]
pub gallery: Vec<UploadedFile>,
```

![Two pictures as cards, each with its buttons, and a place to drop more](images/files-light.png)

New files join the ones already there.

## Which files are taken

The input struct's rules decide. `.accept(..)` only tells the browser which files to offer first, so use
both. `FileKind` has pictures, video, sound, PDF, text, CSV and archives, and
`FileKind::custom(".docx")` is any other.

## Where they go

- **The disk** is `public` unless `.disk("s3")` names another.
- **The directory** is the resource's address, `kits` here, unless `.directory(..)` names another.
- **The name** is the one the file was sent with, made safe, and a random part.

The browser opens files of the `public` disk at `/storage`. If pictures don't show on your machine, check that
`APP_URL` is the address you open, port included.

A file that a browser could run, such as HTML, SVG or a script, is kept with the extension `.bin`, so opening it
downloads it.

## When the record changes

- A new file takes the place of the old one, which is deleted.
- Saving without choosing a file keeps the one there is.
- Deleting the record deletes its files.
- When the save fails, the new file is deleted and the old one stays.

## In the table

```rust
table.column(Kit::photo).image()
```

There is more about pictures in a list in [Tables](../tables.md#pictures-and-colours).
