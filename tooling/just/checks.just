# Repository rules as Python scripts in checks/checks/ (see checks/README.md).
# Run every repository rule in checks/, as CI's repository checks do on every pull request.
checks:
    @cd {{ justfile_directory() }} && python3 checks/run.py
