"""CLI compatibility entry point for glance_tools.hooks.integration."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.hooks.integration import main
    else:
        from glance_tools.hooks.integration import main
    main()
