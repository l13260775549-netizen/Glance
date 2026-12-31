"""CLI compatibility entry point for glance_tools.hooks.configuration."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.hooks.configuration import main
    else:
        from glance_tools.hooks.configuration import main
    main()
