SELECT duplicate_members.path_key, display_path, duplicate_members.logical_bytes, created_unix_seconds,
       created_subsec_nanos, modified_unix_seconds, modified_subsec_nanos, read_only
FROM duplicate_members
JOIN files USING (scan_id, path_key)
WHERE duplicate_members.scan_id = :scan_id
  AND (:search = '' OR instr(lower(display_path), lower(:search)) > 0)
  AND (:file_type = '' OR file_type(display_path) = :file_type)
  AND (:modified_before IS NULL OR modified_unix_seconds < :modified_before
       OR (modified_unix_seconds = :modified_before AND modified_subsec_nanos < :modified_before_nanos))
  AND (:folder_start IS NULL OR (path_key >= :folder_start AND path_key < :folder_end))
