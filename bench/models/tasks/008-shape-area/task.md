Write a function that gives the area of a shape. Declare the enum exactly as shown.

```cairn
enum Shape {
    Circle(double Radius),
    Rect(double Width, double Height),
    Triangle(double Base, double Height),
}

double Area(Shape shape)
```

A circle's area is π times the radius squared (use `Math.PI`), a rectangle's is width times
height, and a triangle's is half its base times its height.
