// Only the framework's `UploadedFile` is stored, so an application type can't be an upload.
struct Scan;

impl navis::Uploaded for Scan {}

fn main() {}
