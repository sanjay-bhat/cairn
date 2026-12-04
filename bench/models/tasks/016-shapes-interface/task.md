Write two records that implement an interface, and a function that uses it. Declare the
interface exactly as shown.

```cairn
interface Shape {
    double Area();
    string Label();
}

record Circle(double Radius)     // implements Shape; its label is "circle"
record Square(double Side)       // implements Shape; its label is "square"

string? LargestLabel(List<Shape> shapes)
```

A circle's area is π times the radius squared (use `Math.PI`); a square's is its side
squared. `LargestLabel` returns the label of the shape with the largest area, or `None` for
an empty list.
