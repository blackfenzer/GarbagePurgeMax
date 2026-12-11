import sqlite3
import unittest
from pathlib import Path


SQL = Path(__file__).resolve().parents[1] / "sql"


class SchemaTests(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        # The app registers the scanner's type names; the schema tests only need the hook.
        self.db.create_function("file_type", 1, lambda path: "Other", deterministic=True)
        schema = "\n".join(
            (SQL / migration).read_text(encoding="utf-8")
            for migration in ("001_initial.sql", "002_exact_duplicates.sql", "003_similar_images.sql", "004_directories.sql", "005_hash_cache.sql", "006_cleanup.sql")
        )
        self.db.executescript(f"PRAGMA foreign_keys = ON; BEGIN;\n{schema}\nCOMMIT;")

    def add_scan(self):
        return self.db.execute(
            """INSERT INTO scans
               (root_key, display_root, started_unix_ms, status, large_file_threshold)
               VALUES (?, '/sample', 1000, 'running', 1073741824)""",
            (b"/sample",),
        ).lastrowid

    def add_file(self, scan_id, key, display, size):
        self.db.execute(
            """INSERT INTO files (scan_id, path_key, display_path, logical_bytes, read_only)
               VALUES (?, ?, ?, ?, 0)""",
            (scan_id, key, display, size),
        )

    def finish_scan(self, scan_id, status):
        self.db.execute(
            "UPDATE scans SET status = ?, finished_unix_ms = 2000 WHERE id = ?",
            (status, scan_id),
        )

    def list_files(self, scan, search="", limit=10, offset=0):
        query = (SQL / "list_files.sql").read_text(encoding="utf-8")
        query += "ORDER BY 3 DESC, 1\nLIMIT :limit OFFSET :offset"
        return self.db.execute(
            query,
            {
                "scan_id": scan, "search": search, "limit": limit, "offset": offset,
                "file_type": "", "modified_before": None, "modified_before_nanos": None,
                "folder_start": None, "folder_end": None,
            },
        ).fetchall()

    def test_history_includes_cancelled_scans_and_excludes_in_progress_scans(self):
        self.assertEqual(self.db.execute("PRAGMA user_version").fetchone(), (6,))
        completed, cancelled, _ = (self.add_scan() for _ in range(3))
        self.finish_scan(completed, "completed")
        self.finish_scan(cancelled, "cancelled")

        query = (SQL / "list_scans.sql").read_text(encoding="utf-8")
        history = self.db.execute(query, {"limit": 10, "offset": 0}).fetchall()
        self.assertEqual([(row[0], row[4]) for row in history], [
            (cancelled, "cancelled"), (completed, "completed"),
        ])

    def test_search_is_literal_scoped_and_paginated_in_size_order(self):
        scan, other_scan = self.add_scan(), self.add_scan()
        self.add_file(scan, b"b", "100%_EXPORT.zip", 900)
        self.add_file(scan, b"a", "50%_Export.zip", 900)
        self.add_file(scan, b"c", "big-export.zip", 1200)
        self.add_file(other_scan, b"d", "other%_export.zip", 2000)

        self.assertEqual([row[0] for row in self.list_files(scan)], [b"c", b"a", b"b"])
        self.assertEqual([row[0] for row in self.list_files(scan, "%_eXpOrT")], [b"a", b"b"])
        self.assertEqual(self.list_files(scan, "%_EXPORT", limit=1, offset=1)[0][0], b"b")

    def test_distinct_native_paths_can_share_a_display_name(self):
        scan = self.add_scan()
        self.add_file(scan, b"file\xff", "file\ufffd", 60)
        self.add_file(scan, b"file\xfe", "file\ufffd", 60)
        self.assertEqual(len(self.list_files(scan)), 2)
        with self.assertRaises(sqlite3.IntegrityError):
            self.add_file(scan, b"file\xff", "same native path", 60)

    def test_rollback_removes_scan_metadata_and_foreign_keys_prevent_orphans(self):
        scan = self.add_scan()
        self.add_file(scan, b"a", "notes.txt", 120)
        self.db.rollback()

        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM scans").fetchone(), (0,))
        self.assertEqual(self.list_files(scan), [])
        with self.assertRaises(sqlite3.IntegrityError):
            self.add_file(scan, b"a", "notes.txt", 120)

    def test_similar_members_need_indexed_files_and_a_bounded_distance(self):
        scan = self.add_scan()
        self.add_file(scan, b"a.jpg", "a.jpg", 10)
        self.db.execute(
            "INSERT INTO similar_image_groups (scan_id, group_id, file_count) VALUES (?, 1, 2)",
            (scan,),
        )
        insert = """INSERT INTO similar_image_members
                    (scan_id, path_key, group_id, position, difference_hash, distance)
                    VALUES (?, ?, 1, ?, -2, ?)"""
        self.db.execute(insert, (scan, b"a.jpg", 0, 0))
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute(insert, (scan, b"missing.jpg", 1, 3))
        self.add_file(scan, b"b.jpg", "b.jpg", 10)
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute(insert, (scan, b"b.jpg", 1, 65))

    def test_folder_and_cache_constraints_and_cascade(self):
        scan = self.add_scan()
        self.db.execute("INSERT INTO directories VALUES (?, ?, 'empty', 1)", (scan, b"empty"))
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("INSERT INTO directories VALUES (?, ?, 'invalid', 2)", (scan, b"invalid"))
        self.db.execute("INSERT INTO hash_cache VALUES (?, 'sha256', ?, ?, ?)", (b"path", b"v1", bytes(32), scan))
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("INSERT INTO hash_cache VALUES (?, 'sha256', ?, ?, ?)", (b"bad", b"v1", bytes(31), scan))
        self.db.execute("DELETE FROM scans WHERE id = ?", (scan,))
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM directories").fetchone(), (0,))
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM hash_cache").fetchone(), (0,))

    def test_cleanup_receipts_state_constraints_and_history_retention(self):
        scan = self.add_scan()
        insert = """INSERT INTO cleanup_items
                    (scan_id, source_key, source_identity, source_proof, reason, state,
                     created_unix_ms, updated_unix_ms)
                    VALUES (?, ?, ?, '{}', 'fixture', ?, 1000, 1000)"""
        item = self.db.execute(insert, (scan, b"source", b"identity", "queued")).lastrowid
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute(insert, (scan, b"source", b"another-id", "queued"))
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("UPDATE cleanup_items SET state = 'trashed' WHERE id = ?", (item,))
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("UPDATE cleanup_items SET state = 'unknown' WHERE id = ?", (item,))
        self.db.execute("UPDATE cleanup_items SET state = 'moving' WHERE id = ?", (item,))
        self.db.execute("UPDATE cleanup_items SET receipt_key = ?, receipt_path = ?, state = 'trashed' WHERE id = ?", (b"opaque", b"trash/path", item))
        self.db.execute("DELETE FROM scans WHERE id = ?", (scan,))
        self.assertEqual(self.db.execute("SELECT state, receipt_key FROM cleanup_items WHERE id = ?", (item,)).fetchone(), ("trashed", b"opaque"))

    def test_upgrade_from_v5_preserves_existing_history(self):
        earlier = sqlite3.connect(":memory:")
        self.addCleanup(earlier.close)
        for name in ("001_initial.sql", "002_exact_duplicates.sql", "003_similar_images.sql", "004_directories.sql", "005_hash_cache.sql"):
            earlier.executescript((SQL / name).read_text())
        earlier.execute("INSERT INTO scans (root_key, display_root, started_unix_ms, finished_unix_ms, status, large_file_threshold) VALUES (?, 'old', 1, 2, 'completed', 100)", (b"old",))
        earlier.executescript((SQL / "006_cleanup.sql").read_text())
        self.assertEqual(earlier.execute("PRAGMA user_version").fetchone(), (6,))
        self.assertEqual(earlier.execute("SELECT display_root, status FROM scans").fetchall(), [("old", "completed")])
        self.assertEqual(earlier.execute("SELECT COUNT(*) FROM cleanup_items").fetchone(), (0,))


if __name__ == "__main__":
    unittest.main()
