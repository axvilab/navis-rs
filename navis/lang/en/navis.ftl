# Navis's own texts, in English. Every other language falls back to these.

## Sign-in page

auth-title = Sign in
auth-heading = Sign in
auth-email = Email
auth-password = Password
auth-show-password = Show password
auth-remember = Remember me
auth-submit = Sign in
auth-sign-out-expired = The page expired, so you are still signed in. Sign out again.
auth-expired = The form expired. Please try again.
auth-throttled = Too many login attempts. Please try again in { $seconds ->
    [one] { $seconds } second
   *[other] { $seconds } seconds
}.
auth-failed = These credentials do not match our records.
auth-error = Signing in failed. Please try again.

## Layout

layout-main-navigation = Main navigation
layout-toggle-sidebar = Show or hide the menu
layout-user-menu = User menu
layout-avatar-alt = Avatar of { $name }
layout-theme = Theme
layout-theme-light = Light
layout-theme-dark = Dark
layout-theme-system = System
layout-density = Density
layout-density-compact = Compact
layout-density-comfortable = Comfortable
layout-density-spacious = Spacious
layout-sign-out = Sign out

## Dashboard

dashboard-title = Dashboard
dashboard-empty-heading = Nothing on the dashboard yet
dashboard-empty-description = Add resources to the panel, and they appear in the menu on the left.

## Tables

table-search = Search
table-columns = Columns
table-column-manager = Column manager
table-columns-reset = Reset
table-columns-apply = Apply
table-column-move-up = Move { $column } up
table-column-move-down = Move { $column } down
table-column-moved = { $column }: position { $position } of { $count }
table-column-drag = Drag to move
table-search-column = Search { $column }
table-list-more = and { $count } more
table-list-expand = Show { $count } more
table-list-collapse = Show { $count } less
table-clear-search = Clear search
table-yes = Yes
table-no = No
table-copy = Copy
table-copied = Copied
table-pagination = Pagination
table-per-page = Per page
table-previous = Previous page
table-next = Next page
table-page = Page { $page }
table-overview = { $count ->
    [1] Showing 1 result
   *[other] Showing { $first } to { $last } of { $total } results
}
table-empty-heading = No { $model } yet
table-empty-description = Records appear here as soon as they are created.
table-no-results-heading = Nothing matches your search
table-no-results-description = Try other words, or clear the search.

## Notifications

notifications-close = Close
errors-title = Error while loading page
errors-body = There was an error while attempting to load this page. Please try again later.
errors-offline-title = No connection
errors-offline-body = The server could not be reached. Check your connection and try again.

## Breadcrumbs

breadcrumbs-label = Breadcrumbs
breadcrumbs-list = List

## Components

components-close = Close
components-otp-digit = Digit { $position } of { $count }
components-confirm-description = Are you sure you would like to do this?
components-confirm = Confirm
components-cancel = Cancel
components-copy = Copy
components-copied = Copied
components-copy-failed = Could not copy
components-apply = Apply
components-loading = Loading

## The component reference
reference-title = Components
reference-subheading = Every component, with a live example, its code and its arguments.
reference-filter = Filter components
reference-filter-placeholder = Filter
reference-none = No component matches.
reference-argument = Argument
reference-type = Type
reference-default = Default
reference-what = What it does
reference-required = required
reference-html = HTML
reference-undescribed = Not described yet.
reference-broken = The example does not render:
reference-stale = Described but missing:

## Error pages
error-403-heading = No access
error-403-description = Your account cannot open this page.
error-404-heading = Page not found
error-404-description = The address may be mistyped, or the page has moved.
error-500-heading = Something went wrong
error-500-description = The page could not be loaded. Try again in a moment.
error-home = Back to the dashboard

session-ending-title = Your session is about to end
session-ending-body = You will be signed out in { "{time}" } without activity.
session-stay = Stay signed in
session-ended-title = Your session has ended
session-ended-body = Sign in again to carry on where you left off.
session-signed-out-elsewhere = You signed out in another tab
error-back = Back to the page
error-401-heading = Your session has ended
error-401-description = Sign in again, and you come back to the page you were on. What the form held was not saved.
error-419-heading = This page has expired
error-419-description = It was open for a long time, or you signed in again in another tab. Go back to the page and send it once more.

widgets-chart-filter = Show
widgets-chart-fold = Fold the chart
widgets-chart-empty = No data yet
widgets-failed = This widget could not be loaded
widgets-account-welcome = Welcome back
auth-sign-out-confirm = Sign out?
auth-sign-out-confirm-description = Anything not saved on this page will be lost.
widgets-table-records = records
table-overview-simple = Showing { $first } to { $last }
table-per-page-all = All
table-first = First page
table-last = Last page
language-name = English
layout-language = Language
layout-skip-to-content = Skip to content

form-new = New { $label }
form-create-title = Create { $label }
form-edit = Edit
form-edit-title = Edit { $title }
breadcrumbs-create = Create
breadcrumbs-edit = Edit
form-create = Create
form-create-another = Create & create another
form-save = Save changes
form-cancel = Cancel
form-delete = Delete
form-delete-heading = Delete { $title }?
form-delete-description = Are you sure you would like to do this?
form-created = Created
form-saved = Saved
form-deleted = Deleted
form-select-placeholder = Select an option
form-unsaved = You have unsaved changes. Leave this page?
form-errors = { $count ->
    [one] One field needs your attention.
   *[other] { $count } fields need your attention.
}
validation-required = The { $field } field is required.
validation-email = Enter a valid email address.
validation-url = Enter a valid web address, starting with https://.
validation-number = Enter a number.
validation-integer = Enter a whole number.
validation-date = Enter a valid date.
validation-date-time = Enter a valid date and time.
validation-time = Enter a valid time.
validation-in = Pick one of the options.
validation-min-length = Enter at least { $min } characters.
validation-max-length = Enter no more than { $max } characters.
validation-min-value = Enter { $min } or more.
validation-max-value = Enter { $max } or less.
validation-unique = This { $field } is already taken.
validation-unsupported = This field cannot be saved.

action-done = Done
action-failed = Something went wrong. Nothing was changed.
action-skipped = { $count ->
    [one] One selected record was left out: you may not do this with it.
   *[other] { $count } selected records were left out: you may not do this with them.
}
action-group = Actions
action-confirm-heading = Are you sure?
action-confirm = Confirm
table-select-all = Select all on this page
table-select-row = Select this row
table-selected = { $count ->
    [one] 1 record selected
   *[other] { $count } records selected
}
table-bulk-actions = Bulk actions
table-actions = Actions
action-delete-selected = Delete selected
action-delete-selected-heading = Delete selected { $plural }

upload-drop = Drop a file here or
upload-replace = Drop a new file here or
upload-choose = choose one
upload-open = Open
upload-remove = Remove
upload-keep = Keep it
upload-removed = It will be removed when you save.
upload-clear = Take back

tags-placeholder = Type and press Enter
tags-remove = Remove { $name }
rows-add = Add a row
rows-remove = Remove the row
rows-up = Move up
rows-down = Move down
rows-empty = No rows yet.
pairs-key = Name
pairs-value = Value
pairs-add = Add a value
pairs-empty = Nothing named yet.

markdown-write = Write
markdown-preview = Preview
markdown-tools = Formatting
markdown-bold = Bold
markdown-italic = Italic
markdown-strike = Strikethrough
markdown-heading = Heading
markdown-link = Link
markdown-quote = Quote
markdown-code = Code
markdown-bullets = Bulleted list
markdown-numbers = Numbered list
markdown-tasks = Checklist
markdown-empty = Nothing to preview yet.
markdown-failed = The preview couldn't be drawn. Try again.

upload-drop-many = Drop files here or
upload-choose-many = choose them
upload-removed-short = Goes when you save
