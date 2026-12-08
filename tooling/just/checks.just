# Repository rules as Python scripts in checks/checks/ (see checks/README.md).
# Run every repository rule in checks/, as every PR CI run does (repository checks).
checks:
    @cd {{ justfile_directory() }} && python3 checks/run.py
