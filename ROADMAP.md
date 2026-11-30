# ROADMAP

## v0.1.0

### Better match syntax

State: TODO

```lingua
\(match lang {
  :zh_CN => "foobar",
  :en_US => "foobar",
})
```

### Basic operators

State: TODO

```lingua
\("foo" + "bar")
\(1 + 1)
```

### Magic header

State: TODO

```lingua
\(__header_begin__)

// ...

\(__header_end__)
```

### Skip space

State: TODO

```lingua
\(".")\(-)
llm.txt
```

### Default value

State: TODO

```lingua
\(basepath or ".")
```

### Better document

State: TODO

### Declare the variable

State: TODO

```lingua
\(__header_begin__)
let foo = "foo" + "bar";
\(__header_end__);

# \(foo)
```

### Template string

State: TODO

```lingua
\(match lang {
  :zh_CN => "Do you know \(foo)?",
  _      => "Oops.",
})
```
