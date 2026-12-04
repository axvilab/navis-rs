# Тексти Navis українською.

## Сторінка входу

auth-title = Вхід
auth-heading = Увійдіть
auth-email = Електронна пошта
auth-password = Пароль
auth-show-password = Показати пароль
auth-remember = Запам’ятати мене
auth-submit = Увійти
auth-sign-out-expired = Сторінка застаріла, тож ви досі в системі. Вийдіть ще раз.
auth-expired = Термін дії форми минув. Спробуйте ще раз.
auth-throttled = Забагато спроб входу. Спробуйте знову через { $seconds ->
    [one] { $seconds } секунду
    [few] { $seconds } секунди
   *[many] { $seconds } секунд
}.
auth-failed = Ці облікові дані не збігаються з нашими записами.
auth-error = Не вдалося увійти. Спробуйте ще раз.

## Макет

layout-main-navigation = Головне меню
layout-toggle-sidebar = Показати або сховати меню
layout-user-menu = Меню користувача
layout-avatar-alt = Аватар { $name }
layout-theme = Тема
layout-theme-light = Світла
layout-theme-dark = Темна
layout-theme-system = Системна
layout-density = Щільність
layout-density-compact = Компактно
layout-density-comfortable = Звичайно
layout-density-spacious = Просторо
layout-sign-out = Вийти

## Панель приладів

dashboard-title = Головна
dashboard-empty-heading = На головній поки нічого немає
dashboard-empty-description = Додайте ресурси до панелі, і вони з’являться в меню ліворуч.

## Таблиці

table-search = Пошук
table-columns = Стовпці
table-column-manager = Керування стовпцями
table-columns-reset = Скинути
table-columns-apply = Застосувати
table-column-move-up = Перемістити «{ $column }» вгору
table-column-move-down = Перемістити «{ $column }» вниз
table-column-moved = «{ $column }»: місце { $position } з { $count }
table-column-drag = Перетягніть, щоб перемістити
table-search-column = Пошук: { $column }
table-list-more = і ще { $count }
table-list-expand = Показати ще { $count }
table-list-collapse = Показати на { $count } менше
table-clear-search = Очистити пошук
table-yes = Так
table-no = Ні
table-copy = Копіювати
table-copied = Скопійовано
table-pagination = Сторінки
table-per-page = На сторінці
table-previous = Попередня сторінка
table-next = Наступна сторінка
table-page = Сторінка { $page }
table-overview = { $count ->
    [1] Показано 1 результат
   *[other] Показано з { $first } по { $last } з { $total }
}
table-empty-heading = Тут поки нічого немає
table-empty-description = Записи з’являться тут, щойно їх створять.
table-no-results-heading = Нічого не знайдено
table-no-results-description = Спробуйте інші слова або очистіть пошук.

## Notifications

notifications-close = Закрити
errors-title = Помилка завантаження сторінки
errors-body = Під час завантаження сторінки сталася помилка. Спробуйте ще раз пізніше.
errors-offline-title = Немає з’єднання
errors-offline-body = Не вдалося зв’язатися із сервером. Перевірте з’єднання та спробуйте ще раз.

## Breadcrumbs

breadcrumbs-label = Навігаційний ланцюжок
breadcrumbs-list = Список

## Components

components-close = Закрити
components-otp-digit = Цифра { $position } з { $count }
components-confirm-description = Ви впевнені, що хочете це зробити?
components-confirm = Підтвердити
components-cancel = Скасувати
components-copy = Копіювати
components-copied = Скопійовано
components-copy-failed = Не вдалося скопіювати
components-apply = Застосувати
components-loading = Завантаження

## The component reference
reference-title = Компоненти
reference-subheading = Кожен компонент: живий приклад, його код і аргументи.
reference-filter = Фільтр компонентів
reference-filter-placeholder = Фільтр
reference-none = Жоден компонент не підходить.
reference-argument = Аргумент
reference-type = Тип
reference-default = За замовчуванням
reference-what = Що робить
reference-required = обов’язковий
reference-html = HTML
reference-undescribed = Ще не описано.
reference-broken = Приклад не рендериться:
reference-stale = Описано, але немає:

## Error pages
error-403-heading = Немає доступу
error-403-description = Ваш обліковий запис не може відкрити цю сторінку.
error-404-heading = Сторінку не знайдено
error-404-description = Можливо, адресу введено з помилкою або сторінку перенесено.
error-500-heading = Щось пішло не так
error-500-description = Не вдалося завантажити сторінку. Спробуйте трохи згодом.
error-home = Повернутися на головну

session-ending-title = Сесія скоро закінчиться
session-ending-body = Без активності вас буде виведено з системи через { "{time}" }.
session-stay = Залишитися в системі
session-ended-title = Сесію завершено
session-ended-body = Увійдіть знову, щоб продовжити з того самого місця.
session-signed-out-elsewhere = Ви вийшли з системи в іншій вкладці
error-back = Назад до сторінки
error-401-heading = Сесію завершено
error-401-description = Увійдіть знову, і ви повернетеся на сторінку, де були. Те, що було у формі, не збережено.
error-419-heading = Сторінка застаріла
error-419-description = Вона була відкрита надто довго або ви увійшли знову в іншій вкладці. Поверніться на сторінку й надішліть ще раз.

widgets-chart-filter = Показати
widgets-chart-fold = Згорнути графік
widgets-chart-empty = Даних поки немає
widgets-failed = Не вдалося завантажити цей віджет
widgets-account-welcome = З поверненням
auth-sign-out-confirm = Вийти з системи?
auth-sign-out-confirm-description = Незбережене на цій сторінці буде втрачено.
widgets-table-records = записи
table-overview-simple = Показано з { $first } по { $last }
table-per-page-all = Усі
table-first = Перша сторінка
table-last = Остання сторінка
language-name = Українська
layout-language = Мова
layout-skip-to-content = Перейти до вмісту

form-new = Створити
form-create-title = { $name }: новий запис
form-edit = Редагувати
form-edit-title = Редагування: { $title }
breadcrumbs-create = Створення
breadcrumbs-edit = Редагування
form-create = Створити
form-create-another = Створити й додати ще
form-save = Зберегти зміни
form-cancel = Скасувати
form-delete = Видалити
form-delete-heading = Видалити «{ $title }»?
form-delete-description = Ви впевнені, що хочете це зробити?
form-created = Створено
form-saved = Збережено
form-deleted = Видалено
form-select-placeholder = Оберіть варіант
form-unsaved = Є незбережені зміни. Покинути сторінку?
form-errors = { $count ->
    [one] { $count } поле потребує уваги.
    [few] { $count } поля потребують уваги.
   *[other] { $count } полів потребують уваги.
}
validation-required = Поле «{ $field }» обов’язкове.
validation-email = Введіть правильну адресу електронної пошти.
validation-url = Введіть правильну вебадресу, що починається з https://.
validation-number = Введіть число.
validation-integer = Введіть ціле число.
validation-date = Введіть правильну дату.
validation-date-time = Введіть правильні дату й час.
validation-time = Введіть правильний час.
validation-in = Оберіть один із варіантів.
validation-min-length = Введіть щонайменше { $min } символів.
validation-max-length = Введіть не більше { $max } символів.
validation-min-value = Введіть { $min } або більше.
validation-max-value = Введіть { $max } або менше.
validation-unique = Таке значення поля «{ $field }» уже є.
validation-unsupported = Це поле не можна зберегти.

action-done = Готово
action-failed = Щось пішло не так. Нічого не змінено.
action-skipped = { $count ->
    [one] { $count } вибраний запис пропущено: вам не можна робити з ним це.
    [few] { $count } вибрані записи пропущено: вам не можна робити з ними це.
   *[other] { $count } вибраних записів пропущено: вам не можна робити з ними це.
}
action-group = Дії
action-confirm-heading = Ви впевнені?
action-confirm = Підтвердити
table-select-all = Вибрати всі на сторінці
table-select-row = Вибрати цей рядок
table-selected = { $count ->
    [one] Вибрано { $count } запис
    [few] Вибрано { $count } записи
   *[other] Вибрано { $count } записів
}
table-bulk-actions = Масові дії
table-actions = Дії
action-delete-selected = Видалити вибрані
action-delete-selected-heading = Видалити вибрані записи?

upload-drop = Перетягніть файл сюди або
upload-replace = Перетягніть новий файл сюди або
upload-choose = оберіть
upload-open = Відкрити
upload-remove = Видалити
upload-keep = Залишити
upload-removed = Файл буде видалено, коли збережете.
upload-clear = Прибрати

tags-placeholder = Введіть і натисніть Enter
tags-remove = Прибрати { $name }
rows-add = Додати рядок
rows-remove = Видалити рядок
rows-up = Вище
rows-down = Нижче
rows-empty = Рядків ще немає.
pairs-key = Назва
pairs-value = Значення
pairs-add = Додати значення
pairs-empty = Значень ще немає.

markdown-write = Текст
markdown-preview = Перегляд
markdown-tools = Форматування
markdown-bold = Жирний
markdown-italic = Курсив
markdown-strike = Закреслений
markdown-heading = Заголовок
markdown-link = Посилання
markdown-quote = Цитата
markdown-code = Код
markdown-bullets = Маркований список
markdown-numbers = Нумерований список
markdown-tasks = Список завдань
markdown-empty = Поки нічого показати.
markdown-failed = Не вдалося показати перегляд. Спробуйте ще раз.

upload-drop-many = Перетягніть файли сюди або
upload-choose-many = оберіть
upload-removed-short = Зникне після збереження
