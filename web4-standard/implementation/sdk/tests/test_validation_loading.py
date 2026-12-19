"""Regression tests for decoded JSON shapes at the SDK schema-loading boundary."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from web4 import validation


class SchemaLoaderGuardrailsTest(unittest.TestCase):
    def setUp(self) -> None:
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = Path(temp.name)
        for name, value in (("_bundled_registry", None), ("_schema_cache", {})):
            patcher = patch.object(validation, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)
        resources = patch("importlib.resources.files", return_value=self.directory)
        resources.start()
        self.addCleanup(resources.stop)

    def write_json(self, filename: str, value: object) -> None:
        (self.directory / filename).write_text(json.dumps(value), encoding="utf-8")

    def test_valid_bundled_registry_is_cached(self) -> None:
        expected = {"lct-jsonld.schema.json": {"type": "object", "properties": {"name": {"type": "string"}}}}
        self.write_json("schema_registry.json", expected)
        registry = validation._load_bundled_registry()
        self.assertEqual(registry, expected)
        self.assertIs(validation._load_bundled_registry(), registry)
        self.assertEqual(validation.get_schema("lct"), expected["lct-jsonld.schema.json"])

    def test_non_object_bundled_registry_rejected_without_cache(self) -> None:
        for value in (None, [], True, 42, "schema"):
            with self.subTest(value=value):
                self.write_json("schema_registry.json", value)
                with self.assertRaisesRegex(ValueError, "schema_registry.json"):
                    validation._load_bundled_registry()
                self.assertIsNone(validation._bundled_registry)

    def test_invalid_bundled_entry_does_not_cache_partial_registry(self) -> None:
        for value in (None, [], True, 42, "schema"):
            with self.subTest(value=value):
                invalid = {"lct-jsonld.schema.json": {"type": "object"}, "bad.schema.json": value}
                self.write_json("schema_registry.json", invalid)
                with self.assertRaisesRegex(ValueError, "bad.schema.json"):
                    validation._load_bundled_registry()
                self.assertIsNone(validation._bundled_registry)
        valid = {"lct-jsonld.schema.json": {"type": "object"}}
        self.write_json("schema_registry.json", valid)
        self.assertEqual(validation._load_bundled_registry(), valid)

    def test_missing_registry_preserves_file_fallback_and_cache(self) -> None:
        expected = {"type": "object", "required": ["name"]}
        self.write_json("lct-jsonld.schema.json", expected)
        self.assertIsNone(validation._load_bundled_registry())
        schema = validation.get_schema("lct", schema_dir=self.directory)
        self.assertEqual(schema, expected)
        self.assertIs(validation.get_schema("lct", schema_dir=self.directory), schema)

    def test_non_object_file_schema_rejected_without_cache(self) -> None:
        for value in (None, [], True, 42, "schema"):
            with self.subTest(value=value):
                self.write_json("lct-jsonld.schema.json", value)
                with self.assertRaisesRegex(ValueError, "lct-jsonld.schema.json"):
                    validation.get_schema("lct", schema_dir=self.directory)
                self.assertNotIn("lct", validation._schema_cache)
        self.write_json("lct-jsonld.schema.json", {"type": "object"})
        self.assertEqual(validation.get_schema("lct", schema_dir=self.directory), {"type": "object"})

    def test_invalid_json_error_propagates(self) -> None:
        (self.directory / "schema_registry.json").write_text("{", encoding="utf-8")
        with self.assertRaises(json.JSONDecodeError):
            validation._load_bundled_registry()
        self.assertIsNone(validation._bundled_registry)
        (self.directory / "schema_registry.json").unlink()
        (self.directory / "lct-jsonld.schema.json").write_text("{", encoding="utf-8")
        with self.assertRaises(json.JSONDecodeError):
            validation.get_schema("lct", schema_dir=self.directory)
        self.assertNotIn("lct", validation._schema_cache)


if __name__ == "__main__":
    unittest.main()
