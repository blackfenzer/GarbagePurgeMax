-- Items moved to the Trash after this scan began are gone, so they are left out.
SELECT path_key, display_path, logical_bytes, created_unix_seconds,
       created_subsec_nanos, modified_unix_seconds, modified_subsec_nanos, read_only
FROM files
WHERE scan_id = :scan_id
  AND (:search = '' OR instr(lower(display_path), lower(:search)) > 0)
  AND (:file_type = '' OR file_type(display_path) = :file_type)
  AND (:modified_before IS NULL OR modified_unix_seconds < :modified_before
       OR (modified_unix_seconds = :modified_before AND modified_subsec_nanos < :modified_before_nanos))
  AND path_key NOT IN (SELECT source_key FROM cleanup_items
       WHERE state IN ('moving', 'trashed', 'restoring')
         AND updated_unix_ms >= (SELECT started_unix_ms FROM scans WHERE id = :scan_id))
  AND (:folder_start IS NULL OR (path_key >= :folder_start AND path_key < :folder_end))
