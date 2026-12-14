Changed

- **Test temp-fixture cleanup has one owner.** `TempDir` and `TestDatadir`
  drop-clean their directory, so tests no longer repeat `remove_dir_all` at
  the end of each case. A fixture whose only remaining use was that cleanup
  is bound as `_dir`, which keeps it alive without an unused-variable
  warning. No production behavior changes.
