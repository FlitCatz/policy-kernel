using Xunit;

public sealed class GreetingTests
{
    [Fact]
    public void FormatsTheGreeting()
    {
        Assert.Equal("Hello policy", Greeting.For("policy"));
    }
}
