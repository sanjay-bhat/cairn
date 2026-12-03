Write a function that reads a version number like `1.12.3`.

```cairn
record Version(int Major, int Minor, int Patch);

Result<Version, string> ParseVersion(string text)
```

Declare the `Version` record exactly as shown. A valid version is three whole numbers, each
written with the digits 0 to 9 and nothing else (no sign), separated by dots, with nothing
else around them. Anything else is an `Err` whose
message says what was wrong (the tests only check that it is an `Err`).
