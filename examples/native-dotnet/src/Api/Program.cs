var app = WebApplication.Create(args);
app.MapGet("/api/greeting", () => new { message = Greeting.For("policy") });
app.Run();

public static class Greeting
{
    public static string For(string name) => $"Hello {name}";
}
